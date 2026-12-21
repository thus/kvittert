//! Receipts: files that are uploaded before the entry they are for.

use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State, rejection::BytesRejection},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Json, Path, Query, books::begin, line};
use crate::{
    AppState,
    auth::{Member, Treasurer},
    error::{Error, Result},
};

const MAX_BYTES: usize = 20 * 1024 * 1024;
/// Of one entry.
const MAX_OF_ENTRY: i64 = 20;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/organizations/{organization}/receipts",
            post(upload).layer(DefaultBodyLimit::max(MAX_BYTES)),
        )
        .route(
            "/organizations/{organization}/receipts/{receipt}",
            get(show),
        )
}

/// What `content` is, by itself rather than by its name: the kinds a browser
/// shows and never runs.
fn kind_of(content: &[u8]) -> Option<&'static str> {
    let head = &content[..content.len().min(1024)];
    if head.windows(5).any(|bytes| bytes == b"%PDF-") {
        Some("application/pdf")
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

#[derive(Deserialize)]
struct Upload {
    name: String,
}

#[derive(Deserialize, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub(super) struct Receipt {
    id: Uuid,
    name: String,
    media_type: String,
    size: i32,
}

async fn upload(
    State(state): State<AppState>,
    by: Treasurer,
    Query(upload): Query<Upload>,
    body: std::result::Result<Bytes, BytesRejection>,
) -> Result<(StatusCode, Json<Receipt>)> {
    let content = body.map_err(|rejection| {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Error::TooLarge
        } else {
            Error::BadRequest(rejection.body_text())
        }
    })?;
    let name = line("name", &upload.name, 200)?;
    let media_type = kind_of(&content).ok_or(Error::invalid("receipts", "not_a_receipt"))?;
    let receipt = sqlx::query_as(
        "insert into receipts (organization_id, name, media_type, content, uploaded_by)
         values ($1, $2, $3, $4, $5) returning id, name, media_type, size",
    )
    .bind(by.organization)
    .bind(&name)
    .bind(media_type)
    .bind(&content[..])
    .bind(by.id)
    .fetch_one(&state.db)
    .await?;
    Ok((StatusCode::CREATED, Json(receipt)))
}

/// Has `receipts` be of `entry`, after those it has. Each is of no other,
/// but one that was reversed, as this may be what corrects it.
pub(super) async fn attach(
    tx: &mut PgConnection,
    organization: Uuid,
    entry: Uuid,
    receipts: &[Uuid],
) -> Result<()> {
    let free: i64 = sqlx::query_scalar(
        "select count(*) from receipts r
         where r.organization_id = $1 and r.id = any ($2)
             and not exists (
                 select from entry_receipts e
                 where e.receipt_id = r.id
                     and not exists (select from entries x where x.reverses = e.entry_id))",
    )
    .bind(organization)
    .bind(receipts)
    .fetch_one(&mut *tx)
    .await?;
    if usize::try_from(free) != Ok(receipts.len()) {
        return Err(Error::invalid("receipts", "receipt_gone"));
    }
    sqlx::query(
        "insert into entry_receipts (organization_id, entry_id, receipt_id, position)
         select $1, $2, new.id,
                new.number + (select count(*) from entry_receipts where entry_id = $2)
         from unnest($3::uuid[]) with ordinality as new (id, number)",
    )
    .bind(organization)
    .bind(entry)
    .bind(receipts)
    .execute(&mut *tx)
    .await?;
    let count: i64 = sqlx::query_scalar("select count(*) from entry_receipts where entry_id = $1")
        .bind(entry)
        .fetch_one(tx)
        .await?;
    if count > MAX_OF_ENTRY {
        return Err(Error::invalid("receipts", "too_many"));
    }
    Ok(())
}

#[derive(Deserialize)]
struct ReceiptPath {
    receipt: Uuid,
}

/// The file, for the browser to show. It has none of the policy of the pages
/// here, which would keep some browsers from showing a PDF: it is of a kind
/// that runs nothing, which `nosniff` holds them to.
async fn show(
    State(state): State<AppState>,
    by: Member,
    Path(ReceiptPath { receipt }): Path<ReceiptPath>,
) -> Result<Response> {
    let (name, media_type, content): (String, String, Vec<u8>) = sqlx::query_as(
        "select name, media_type, content from receipts where organization_id = $1 and id = $2",
    )
    .bind(by.organization)
    .bind(receipt)
    .fetch_optional(&state.db)
    .await?
    .ok_or(Error::NotFound)?;
    let name: String = url::form_urlencoded::byte_serialize(name.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    let header = |value: &str| {
        HeaderValue::from_str(value).map_err(|error| Error::Internal(anyhow::Error::new(error)))
    };
    Ok((
        [
            (header::CONTENT_TYPE, header(&media_type)?),
            (
                header::CONTENT_DISPOSITION,
                header(&format!("inline; filename*=UTF-8''{name}"))?,
            ),
            (
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("frame-ancestors 'none'"),
            ),
        ],
        content,
    )
        .into_response())
}

/// Adds receipts to what is recorded already, as they turn up. Those it has
/// are left as they are, as they may be sent again.
pub(super) async fn add(
    state: &AppState,
    by: &Treasurer,
    entry: Uuid,
    receipts: &[Uuid],
) -> Result<()> {
    use crate::changes::{self, Kind};
    let mut tx = begin(state, by).await?;
    let known: bool = sqlx::query_scalar(
        "select exists (select from entries
                        where organization_id = $1 and id = $2 and kind <> 'reversal')",
    )
    .bind(by.organization)
    .bind(entry)
    .fetch_one(&mut *tx)
    .await?;
    if !known {
        return Err(Error::NotFound);
    }
    let had: Vec<Uuid> =
        sqlx::query_scalar("select receipt_id from entry_receipts where entry_id = $1")
            .bind(entry)
            .fetch_all(&mut *tx)
            .await?;
    let receipts: Vec<Uuid> = receipts
        .iter()
        .copied()
        .filter(|receipt| !had.contains(receipt))
        .collect();
    if receipts.is_empty() {
        return Ok(());
    }
    attach(&mut tx, by.organization, entry, &receipts).await?;
    let detail = serde_json::json!({ "entry": entry, "receipts": receipts });
    changes::add(&mut tx, by.organization, by.id, Kind::ReceiptsAdded, detail).await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::kind_of;

    #[test]
    fn a_receipt_is_known_by_what_it_is() {
        assert_eq!(kind_of(b"\n%PDF-1.7 ..."), Some("application/pdf"));
        assert_eq!(kind_of(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(kind_of(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(kind_of(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(kind_of(b"<svg onload=alert(1)>"), None);
        assert_eq!(kind_of(b""), None);
    }
}
