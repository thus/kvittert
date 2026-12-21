//! Whether the process runs (`/healthz`) and whether it can serve
//! (`/readyz`), for orchestrators.

use std::time::Duration;

use axum::{Router, extract::State, http::StatusCode, routing::get};

use crate::AppState;

/// How long the database may take to answer: one that answers later is as
/// good as down to whoever waits.
const DB_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/healthz", get(async || "ok"))
        .route("/readyz", get(ready))
}

async fn ready(State(state): State<AppState>) -> Result<&'static str, StatusCode> {
    let ping = sqlx::query("select 1").execute(&state.db);
    let error = match tokio::time::timeout(DB_TIMEOUT, ping).await {
        Ok(Ok(_)) => return Ok("ok"),
        Ok(Err(error)) => error.to_string(),
        Err(error) => error.to_string(),
    };
    tracing::warn!("not ready: {error}");
    Err(StatusCode::SERVICE_UNAVAILABLE)
}
