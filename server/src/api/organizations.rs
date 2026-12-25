//! Making organizations, which those named in the configuration do: for
//! themselves, or for someone else, whose accounts they then never see: only
//! how much room they take (`storage`). They can also change the names, as its
//! own administrators can.

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    routing::{delete, get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    Json, Path, line,
    people::{self, Roles, make_invitation},
};
use crate::{
    AppState,
    auth::Viewer,
    changes::{self, Kind},
    error::{Error, Result},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/organizations", get(waiting).post(make))
        .route("/organizations/{organization}", delete(withdraw))
        .route("/organizations/{organization}/name", put(rename))
        .route(
            "/organizations/{organization}/first-invitation",
            post(invite_anew),
        )
}

/// What its first administrator is to be.
const FIRST: Roles = Roles {
    treasurer: false,
    administrator: true,
};

pub(super) fn check_operator(viewer: &Viewer) -> Result<()> {
    if viewer.operator {
        Ok(())
    } else {
        Err(Error::Forbidden("not_allowed"))
    }
}

/// An organization that nobody has come to yet.
#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Waiting {
    id: Uuid,
    name: String,
    /// Who is invited, if anyone is, and how long.
    invited: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    expires_at: Option<OffsetDateTime>,
    expired: bool,
}

/// Those that wait for their first administrator.
async fn waiting(State(state): State<AppState>, viewer: Viewer) -> Result<Json<Vec<Waiting>>> {
    check_operator(&viewer)?;
    let waiting = sqlx::query_as(
        r#"select o.id, o.name, i.name as invited, i.expires_at,
                  coalesce(i.expires_at <= now(), true) as expired
           from organizations o
                left join (invitations i join users u
                           on u.id = i.created_by and u.operator_email is not null)
                     on i.organization_id = o.id and i.used_at is null
           where o.withdrawn_at is null
               and not exists (select from members m where m.organization_id = o.id)
           order by o.name collate "nb-x-icu", o.id"#,
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(waiting))
}

#[derive(Deserialize)]
struct NewOrganization {
    name: String,
    /// Who is to be its administrator, if it is not who makes it.
    administrator: Option<String>,
}

#[derive(Serialize)]
struct Made {
    id: Uuid,
    /// For its administrator, if that is someone else.
    invitation: Option<people::Made>,
}

/// Makes an organization, with who makes it as its administrator, or an
/// invitation for who is to be.
async fn make(
    State(state): State<AppState>,
    viewer: Viewer,
    Json(new): Json<NewOrganization>,
) -> Result<(StatusCode, Json<Made>)> {
    check_operator(&viewer)?;
    let name = line("name", &new.name, 100)?;
    let administrator = new
        .administrator
        .map(|name| line("administrator", &name, 100))
        .transpose()?;
    let mut tx = state.db.begin().await?;
    let id = sqlx::query_scalar("insert into organizations (name) values ($1) returning id")
        .bind(&name)
        .fetch_one(&mut *tx)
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
    let invitation = if let Some(administrator) = administrator {
        Some(
            make_invitation(
                &mut tx,
                &state.config.public_url,
                id,
                Some(viewer.id),
                &administrator,
                FIRST,
            )
            .await?,
        )
    } else {
        sqlx::query(
            "insert into members (organization_id, user_id, treasurer, administrator)
             values ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(viewer.id)
        .bind(FIRST.treasurer)
        .bind(FIRST.administrator)
        .execute(&mut *tx)
        .await?;
        None
    };
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Made { id, invitation })))
}

#[derive(Deserialize)]
struct Item {
    organization: Uuid,
}

/// Begins a change of an organization that waits for its first administrator.
/// Once it has one, those who make organizations have no say in it: this
/// must never be a way in. It is locked, as by who uses an invitation.
async fn begin(
    state: &AppState,
    viewer: &Viewer,
    organization: Uuid,
) -> Result<Transaction<'static, Postgres>> {
    check_operator(viewer)?;
    let mut tx = state.db.begin().await?;
    sqlx::query("select from organizations where id = $1 for no key update")
        .bind(organization)
        .execute(&mut *tx)
        .await?;
    let waits: bool = sqlx::query_scalar(
        "select exists (select from organizations where id = $1 and withdrawn_at is null)
                and not exists (select from members where organization_id = $1)",
    )
    .bind(organization)
    .fetch_one(&mut *tx)
    .await?;
    if waits { Ok(tx) } else { Err(Error::NotFound) }
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

/// Gives an organization another name, by an administrator of it or by who
/// may make them, which its administrators are then told.
async fn rename(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(Item { organization }): Path<Item>,
    Json(new): Json<Name>,
) -> Result<StatusCode> {
    let mut tx = state.db.begin().await?;
    let was: Option<String> = sqlx::query_scalar(
        "select name from organizations where id = $1 and withdrawn_at is null
         for no key update",
    )
    .bind(organization)
    .fetch_optional(&mut *tx)
    .await?;
    // Read once it is locked, as who has access may have changed meanwhile.
    let administrator: Option<bool> = sqlx::query_scalar(
        "select administrator from members where organization_id = $1 and user_id = $2",
    )
    .bind(organization)
    .bind(viewer.id)
    .fetch_optional(&mut *tx)
    .await?;
    let own = administrator == Some(true);
    if !own && !viewer.operator {
        return Err(administrator.map_or(Error::NotFound, |_| Error::Forbidden("not_allowed")));
    }
    let was = was.ok_or(Error::NotFound)?;
    let name = line("name", &new.name, 100)?;
    if name == was {
        return Ok(StatusCode::NO_CONTENT);
    }
    sqlx::query("update organizations set name = $2 where id = $1")
        .bind(organization)
        .bind(&name)
        .execute(&mut *tx)
        .await?;
    let mut detail = json!({ "was": was, "is": name });
    if !own {
        detail["operator"] = json!(true);
    }
    let kind = Kind::OrganizationRenamed;
    changes::add(&mut tx, organization, viewer.id, kind, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Withdraws the invitation there is, if any.
async fn withdraw_invitation(
    tx: &mut PgConnection,
    viewer: &Viewer,
    organization: Uuid,
) -> Result<()> {
    let gone: Vec<(Uuid, String)> = sqlx::query_as(
        "delete from invitations where organization_id = $1 and used_at is null returning id, name",
    )
    .bind(organization)
    .fetch_all(&mut *tx)
    .await?;
    for (id, name) in gone {
        let detail = json!({ "invitation": id, "name": name });
        changes::add(
            tx,
            organization,
            viewer.id,
            Kind::InvitationWithdrawn,
            detail,
        )
        .await?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct NewFirst {
    name: String,
}

/// Makes a new link in place of one that is lost or too old.
async fn invite_anew(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(Item { organization }): Path<Item>,
    Json(new): Json<NewFirst>,
) -> Result<(StatusCode, Json<people::Made>)> {
    let mut tx = begin(&state, &viewer, organization).await?;
    let name = line("name", &new.name, 100)?;
    withdraw_invitation(&mut tx, &viewer, organization).await?;
    let made = make_invitation(
        &mut tx,
        &state.config.public_url,
        organization,
        Some(viewer.id),
        &name,
        FIRST,
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(made)))
}

async fn withdraw(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(Item { organization }): Path<Item>,
) -> Result<StatusCode> {
    let mut tx = begin(&state, &viewer, organization).await?;
    withdraw_invitation(&mut tx, &viewer, organization).await?;
    sqlx::query("update organizations set withdrawn_at = now() where id = $1")
        .bind(organization)
        .execute(&mut *tx)
        .await?;
    changes::add(
        &mut tx,
        organization,
        viewer.id,
        Kind::OrganizationWithdrawn,
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
