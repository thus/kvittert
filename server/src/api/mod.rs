//! The JSON API under `/api`.

mod organizations;
mod people;

use axum::{
    Router,
    extract::{FromRequest, FromRequestParts, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, put},
};
use serde::{Deserialize, Serialize};
use sign_in::Provider;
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

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/me", get(me))
        .route("/me/language", put(set_language))
        .merge(organizations::routes())
        .merge(people::routes())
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

/// A line of text, with no more than single spaces, that must not be empty:
/// what is pasted often has tabs or line ends.
fn line(field: &'static str, text: &str, most: usize) -> Result<String> {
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
