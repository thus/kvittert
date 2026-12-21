//! Errors as clients see them: a status and a stable code, which the UI
//! turns into text.

use axum::{
    Json,
    extract::rejection::{JsonRejection, PathRejection, QueryRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not signed in")]
    Unauthenticated,
    #[error("not allowed: {0}")]
    Forbidden(&'static str),
    #[error("not found")]
    NotFound,
    /// The request is at odds with the current state.
    #[error("conflict: {0}")]
    Conflict(&'static str),
    /// A field's value is refused.
    #[error("invalid {field}: {code}")]
    Invalid {
        field: &'static str,
        code: &'static str,
    },
    /// The request itself cannot be read.
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("too large")]
    TooLarge,
    #[error("timed out")]
    TimedOut,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl Error {
    pub(crate) fn invalid(field: &'static str, code: &'static str) -> Self {
        Self::Invalid { field, code }
    }
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self::Internal(error.into())
    }
}

impl From<JsonRejection> for Error {
    fn from(rejection: JsonRejection) -> Self {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Self::TooLarge
        } else {
            Self::BadRequest(rejection.body_text())
        }
    }
}

impl From<PathRejection> for Error {
    fn from(_: PathRejection) -> Self {
        Self::NotFound
    }
}

impl From<QueryRejection> for Error {
    fn from(rejection: QueryRejection) -> Self {
        Self::BadRequest(rejection.body_text())
    }
}

#[derive(Serialize)]
struct Body<'a> {
    code: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<&'a str>,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code, field, detail) = match &self {
            Self::Unauthenticated => (StatusCode::UNAUTHORIZED, "unauthenticated", None, None),
            Self::Forbidden(code) => (StatusCode::FORBIDDEN, *code, None, None),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found", None, None),
            Self::Conflict(code) => (StatusCode::CONFLICT, *code, None, None),
            Self::Invalid { field, code } => {
                (StatusCode::UNPROCESSABLE_ENTITY, *code, Some(*field), None)
            }
            Self::BadRequest(detail) => (
                StatusCode::BAD_REQUEST,
                "bad_request",
                None,
                Some(detail.as_str()),
            ),
            Self::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "too_large", None, None),
            Self::TimedOut => (StatusCode::REQUEST_TIMEOUT, "timed_out", None, None),
            Self::Internal(error) => {
                tracing::error!("request failed: {error:#}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", None, None)
            }
        };
        (
            status,
            Json(Body {
                code,
                field,
                detail,
            }),
        )
            .into_response()
    }
}
