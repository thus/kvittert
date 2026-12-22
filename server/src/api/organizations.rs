//! Making organizations, which those named in the configuration do.

use axum::{Router, extract::State, http::StatusCode, routing::post};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use super::{Json, line};
use crate::{
    AppState,
    auth::Viewer,
    changes::{self, Kind},
    error::{Error, Result},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/organizations", post(make))
}

#[derive(Deserialize)]
struct NewOrganization {
    name: String,
}

#[derive(Serialize)]
struct Made {
    id: Uuid,
}

/// Makes the organization, with who makes it as its administrator. Only one,
/// until the UI lets one choose between them.
async fn make(
    State(state): State<AppState>,
    viewer: Viewer,
    Json(new): Json<NewOrganization>,
) -> Result<(StatusCode, Json<Made>)> {
    if !viewer.operator {
        return Err(Error::Forbidden("not_allowed"));
    }
    let name = line("name", &new.name, 100)?;
    let mut tx = state.db.begin().await?;
    // For two not to be made at once.
    sqlx::query("lock table organizations in share row exclusive mode")
        .execute(&mut *tx)
        .await?;
    let exists: bool = sqlx::query_scalar("select exists (select from organizations)")
        .fetch_one(&mut *tx)
        .await?;
    if exists {
        return Err(Error::Conflict("organization_exists"));
    }
    let id = sqlx::query_scalar("insert into organizations (name) values ($1) returning id")
        .bind(&name)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query(
        "insert into members (organization_id, user_id, treasurer, administrator)
         values ($1, $2, false, true)",
    )
    .bind(id)
    .bind(viewer.id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "insert into accounts (organization_id, kind, name, opening, number)
         values ($1, 'owed', 'Skyldige utlegg', 0, 2910)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let detail = json!({ "name": name });
    changes::add(&mut tx, id, viewer.id, Kind::OrganizationMade, detail).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Made { id })))
}
