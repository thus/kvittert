//! How much room organizations take: each for its administrators, and all for
//! those who may make them, who learn nothing else of what is in them.

use axum::{Router, extract::State, routing::get};
use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{Json, organizations::check_operator};
use crate::{
    AppState,
    auth::{Administrator, Viewer},
    error::Result,
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/storage", get(all))
        .route("/organizations/{organization}/storage", get(one))
}

/// Of the receipts, which are nearly all there is. The rest is in tables that
/// organizations share, and is counted only in the whole database.
#[derive(Serialize, sqlx::FromRow)]
struct Used {
    receipts: i64,
    bytes: i64,
}

async fn one(State(state): State<AppState>, by: Administrator) -> Result<Json<Used>> {
    let used = sqlx::query_as(
        "select count(*) as receipts, coalesce(sum(size), 0) as bytes
         from receipts where organization_id = $1",
    )
    .bind(by.organization)
    .fetch_one(&state.db)
    .await?;
    Ok(Json(used))
}

#[derive(Serialize)]
struct Storage {
    /// Bytes of the whole database, with what is of no organization.
    database: i64,
    organizations: Vec<Organization>,
}

/// One that is in use. Its ID is for changing its name, and lets nobody in.
#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Organization {
    id: Uuid,
    name: String,
    #[serde(with = "time::serde::rfc3339")]
    made_at: OffsetDateTime,
    #[serde(flatten)]
    #[sqlx(flatten)]
    used: Used,
}

async fn all(State(state): State<AppState>, viewer: Viewer) -> Result<Json<Storage>> {
    check_operator(&viewer)?;
    let database = sqlx::query_scalar("select pg_database_size(current_database())")
        .fetch_one(&state.db)
        .await?;
    let organizations = sqlx::query_as(
        r#"select o.id, o.name, o.created_at as made_at, coalesce(r.receipts, 0) as receipts,
                  coalesce(r.bytes, 0) as bytes
           from organizations o
                left join (select organization_id, count(*) as receipts, sum(size) as bytes
                           from receipts group by organization_id) r
                     on r.organization_id = o.id
           where exists (select from members m where m.organization_id = o.id)
           order by bytes desc, o.name collate "nb-x-icu", o.id"#,
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(Storage {
        database,
        organizations,
    }))
}
