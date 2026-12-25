//! The JSON API under `/api`.

mod bank;
mod books;
mod budget;
mod entries;
mod organizations;
mod payments;
mod people;
mod receipts;
mod reports;
mod storage;
mod years;

pub(crate) use people::{Roles, make_invitation};

use axum::{
    Router,
    extract::{FromRequest, FromRequestParts, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, put},
};
use serde::{Deserialize, Serialize};
use sign_in::Provider;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::{
    AppState,
    auth::Viewer,
    error::{Error, Result},
    language::Language,
};

/// `axum::Json`, with this API's errors.
#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(Error))]
struct Json<T>(T);

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        axum::Json(self.0).into_response()
    }
}

#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(Error))]
struct Path<T>(T);

#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(Error))]
struct Query<T>(T);

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/me", get(me))
        .route("/me/language", put(set_language))
        .merge(organizations::routes())
        .merge(people::routes())
        .merge(books::routes())
        .merge(entries::routes())
        .merge(payments::routes())
        .merge(receipts::routes())
        .merge(bank::routes())
        .merge(reports::routes())
        .merge(years::routes())
        .merge(budget::routes())
        .merge(storage::routes())
        .fallback(async || Error::NotFound)
}

#[derive(Serialize)]
struct Me {
    id: Uuid,
    name: String,
    email: Option<String>,
    provider: Provider,
    language: Language,
    /// Whether they may make organizations.
    operator: bool,
    organizations: Vec<Membership>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Membership {
    id: Uuid,
    name: String,
    treasurer: bool,
    administrator: bool,
}

/// Who is signed in, and what they have access to.
async fn me(State(state): State<AppState>, viewer: Viewer) -> Result<Json<Me>> {
    let organizations = sqlx::query_as(
        r#"select o.id, o.name, m.treasurer, m.administrator
           from members m join organizations o on o.id = m.organization_id
           where m.user_id = $1
           order by o.name collate "nb-x-icu", o.id"#,
    )
    .bind(viewer.id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(Me {
        id: viewer.id,
        name: viewer.name,
        email: viewer.email,
        provider: viewer.provider,
        language: viewer.language,
        operator: viewer.operator,
        organizations,
    }))
}

#[derive(Deserialize)]
struct NewLanguage {
    language: Language,
}

async fn set_language(
    State(state): State<AppState>,
    viewer: Viewer,
    Json(new): Json<NewLanguage>,
) -> Result<StatusCode> {
    sqlx::query("update users set language = $2 where id = $1")
        .bind(viewer.id)
        .bind(new.language)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// What a change takes to make.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Right {
    Treasurer,
    Administrator,
}

/// Begins a change of an organization, one at a time in each, by `user`, who
/// may still make it as their turn comes.
async fn begin(
    state: &AppState,
    organization: Uuid,
    user: Uuid,
    right: Right,
) -> Result<Transaction<'static, Postgres>> {
    let mut tx = state.db.begin().await?;
    // Not `for update`, which what refers to the organization would wait for.
    sqlx::query("select from organizations where id = $1 for no key update")
        .bind(organization)
        .execute(&mut *tx)
        .await?;
    let still: Option<(bool, bool)> = sqlx::query_as(
        "select treasurer, administrator from members
         where organization_id = $1 and user_id = $2",
    )
    .bind(organization)
    .bind(user)
    .fetch_optional(&mut *tx)
    .await?;
    let (treasurer, administrator) = still.ok_or(Error::NotFound)?;
    let may = match right {
        Right::Treasurer => treasurer,
        Right::Administrator => administrator,
    };
    if may {
        Ok(tx)
    } else {
        Err(Error::Forbidden("not_allowed"))
    }
}

/// As `line`, of what need not be there.
fn optional_line(field: &'static str, text: Option<&str>, most: usize) -> Result<Option<String>> {
    text.filter(|text| !text.trim().is_empty())
        .map(|text| line(field, text, most))
        .transpose()
}

/// A line of text, with no more than single spaces, that must not be empty:
/// what is pasted often has tabs or line ends.
pub(crate) fn line(field: &'static str, text: &str, most: usize) -> Result<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err(Error::invalid(field, "required"));
    }
    if text.chars().any(char::is_control) {
        return Err(Error::invalid(field, "not_a_line"));
    }
    if text.chars().count() > most {
        return Err(Error::invalid(field, "too_long"));
    }
    Ok(text)
}
