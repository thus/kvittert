//! Who has access to an organization, for its administrators: inviting and
//! removing people, and what each may do.

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    routing::{delete, get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sign_in::{Provider, hash, random_token};
use sqlx::{PgConnection, Postgres, Transaction};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use super::{Json, Path, Right, line};
use crate::{
    AppState,
    auth::Administrator,
    changes::{self, Kind},
    error::{Error, Result},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/organizations/{organization}/people", get(list))
        .route(
            "/organizations/{organization}/members/{user}",
            put(set_roles).delete(remove),
        )
        .route("/organizations/{organization}/invitations", post(invite))
        .route(
            "/organizations/{organization}/invitations/{invitation}",
            delete(withdraw),
        )
}

/// How long an invitation can be used.
const INVITATION_DAYS: i32 = 7;
/// The most that are unused at once.
const MOST_INVITATIONS: i64 = 50;

#[derive(Serialize)]
struct People {
    members: Vec<Person>,
    invitations: Vec<Open>,
    renamed: Option<Renamed>,
}

/// The latest change of the organization's name.
#[derive(Serialize, sqlx::FromRow)]
struct Renamed {
    was: String,
    by: String,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    /// Whether it was by who makes organizations, rather than one of its own.
    operator: bool,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Person {
    id: Uuid,
    name: String,
    email: Option<String>,
    /// Whether the provider vouched for `email`.
    email_verified: bool,
    provider: Provider,
    #[serde(flatten)]
    #[sqlx(flatten)]
    roles: Roles,
    /// Who the invitation they came by was for, for others to see if it was
    /// used by someone else.
    invited_as: Option<String>,
    /// Whether that was made on the server, rather than by an administrator.
    by_server: bool,
    #[serde(with = "time::serde::rfc3339")]
    joined_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    last_sign_in: OffsetDateTime,
}

/// An invitation that is not used.
#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Open {
    id: Uuid,
    name: String,
    treasurer: bool,
    administrator: bool,
    /// None if it was made on the server.
    invited_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
    expired: bool,
}

async fn list(State(state): State<AppState>, by: Administrator) -> Result<Json<People>> {
    let members = sqlx::query_as(
        r#"select u.id, u.name, u.email, u.email_verified, u.provider, m.treasurer,
                  m.administrator, m.joined_at, u.last_login_at as last_sign_in,
                  i.name as invited_as, i.id is not null and i.created_by is null as by_server
           from members m
                join users u on u.id = m.user_id
                left join lateral (select * from invitations i
                                   where i.organization_id = m.organization_id
                                       and i.used_by = m.user_id
                                   order by i.used_at desc limit 1) i on true
           where m.organization_id = $1
           order by u.name collate "nb-x-icu", u.id"#,
    )
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    let invitations = sqlx::query_as(
        "select i.id, i.name, i.treasurer, i.administrator, u.name as invited_by,
                i.expires_at, i.expires_at <= now() as expired
         from invitations i left join users u on u.id = i.created_by
         where i.organization_id = $1 and i.used_at is null
         order by i.created_at desc, i.id",
    )
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    let renamed = sqlx::query_as(
        "select c.detail ->> 'was' as was, u.name as by, c.at,
                coalesce((c.detail ->> 'operator')::boolean, false) as operator
         from changes c join users u on u.id = c.user_id
         where c.organization_id = $1 and c.kind = 'organization_renamed'
         order by c.id desc limit 1",
    )
    .bind(by.organization)
    .fetch_optional(&state.db)
    .await?;
    Ok(Json(People {
        members,
        invitations,
        renamed,
    }))
}

async fn begin(state: &AppState, by: &Administrator) -> Result<Transaction<'static, Postgres>> {
    super::begin(state, by.organization, by.id, Right::Administrator).await
}

/// Refuses a change that has left nobody to say who has access.
async fn keep_an_administrator(tx: &mut PgConnection, organization: Uuid) -> Result<()> {
    let some: bool = sqlx::query_scalar(
        "select exists (select from members where organization_id = $1 and administrator)",
    )
    .bind(organization)
    .fetch_one(tx)
    .await?;
    if some {
        Ok(())
    } else {
        Err(Error::Conflict("last_administrator"))
    }
}

/// Withdraws the unused invitations that `user` made, who may make none any
/// more, and those made on the server: they could be a way back in.
async fn withdraw_all_of(tx: &mut PgConnection, by: &Administrator, user: Uuid) -> Result<()> {
    let withdrawn: Vec<(Uuid, String)> = sqlx::query_as(
        "delete from invitations
         where organization_id = $1 and (created_by = $2 or created_by is null)
             and used_at is null
         returning id, name",
    )
    .bind(by.organization)
    .bind(user)
    .fetch_all(&mut *tx)
    .await?;
    for (invitation, name) in withdrawn {
        note_withdrawn(tx, by, invitation, &name).await?;
    }
    Ok(())
}

async fn note_withdrawn(
    tx: &mut PgConnection,
    by: &Administrator,
    invitation: Uuid,
    name: &str,
) -> Result<()> {
    let detail = json!({ "invitation": invitation, "name": name });
    changes::add(
        tx,
        by.organization,
        by.id,
        Kind::InvitationWithdrawn,
        detail,
    )
    .await
}

#[derive(Clone, Copy, Deserialize, Serialize, sqlx::FromRow)]
pub(crate) struct Roles {
    pub(crate) treasurer: bool,
    pub(crate) administrator: bool,
}

#[derive(Deserialize)]
struct MemberPath {
    user: Uuid,
}

async fn set_roles(
    State(state): State<AppState>,
    by: Administrator,
    Path(MemberPath { user }): Path<MemberPath>,
    Json(roles): Json<Roles>,
) -> Result<StatusCode> {
    let mut tx = begin(&state, &by).await?;
    let changed = sqlx::query(
        "update members set treasurer = $3, administrator = $4
         where organization_id = $1 and user_id = $2",
    )
    .bind(by.organization)
    .bind(user)
    .bind(roles.treasurer)
    .bind(roles.administrator)
    .execute(&mut *tx)
    .await?;
    if changed.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    keep_an_administrator(&mut tx, by.organization).await?;
    let detail = json!({
        "user": user,
        "treasurer": roles.treasurer,
        "administrator": roles.administrator,
    });
    changes::add(&mut tx, by.organization, by.id, Kind::RolesChanged, detail).await?;
    if !roles.administrator {
        withdraw_all_of(&mut tx, &by, user).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes someone's access away at once. They are still known, by what they
/// have done.
async fn remove(
    State(state): State<AppState>,
    by: Administrator,
    Path(MemberPath { user }): Path<MemberPath>,
) -> Result<StatusCode> {
    let mut tx = begin(&state, &by).await?;
    // Before who has access is changed, for them not to sign in meanwhile.
    sqlx::query("select from users where id = $1 for no key update")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    let removed = sqlx::query("delete from members where organization_id = $1 and user_id = $2")
        .bind(by.organization)
        .bind(user)
        .execute(&mut *tx)
        .await?;
    if removed.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    keep_an_administrator(&mut tx, by.organization).await?;
    // Which would be of use again if they are invited anew.
    sqlx::query(
        "delete from sessions s using users u
         where s.user_id = $1 and u.id = s.user_id and u.operator_email is null
             and not exists (select from members m where m.user_id = u.id)",
    )
    .bind(user)
    .execute(&mut *tx)
    .await?;
    let detail = json!({ "user": user });
    changes::add(&mut tx, by.organization, by.id, Kind::MemberRemoved, detail).await?;
    withdraw_all_of(&mut tx, &by, user).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct NewInvitation {
    /// Who it is for.
    name: String,
    #[serde(flatten)]
    roles: Roles,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Made {
    id: Uuid,
    /// The address to send, which is told only now.
    pub(crate) url: String,
    #[serde(with = "time::serde::rfc3339")]
    pub(crate) expires_at: OffsetDateTime,
}

async fn invite(
    State(state): State<AppState>,
    by: Administrator,
    Json(new): Json<NewInvitation>,
) -> Result<(StatusCode, Json<Made>)> {
    let name = line("name", &new.name, 100)?;
    let mut tx = begin(&state, &by).await?;
    let unused: i64 = sqlx::query_scalar(
        "select count(*) from invitations where organization_id = $1 and used_at is null",
    )
    .bind(by.organization)
    .fetch_one(&mut *tx)
    .await?;
    if unused >= MOST_INVITATIONS {
        return Err(Error::Conflict("too_many_invitations"));
    }
    let made = make_invitation(
        &mut tx,
        &state.config.public_url,
        by.organization,
        Some(by.id),
        &name,
        new.roles,
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(made)))
}

/// Makes an invitation to `organization` by `by`, who is none if it is made on
/// the server, for `name` to have `roles`.
pub(crate) async fn make_invitation(
    tx: &mut PgConnection,
    public_url: &Url,
    organization: Uuid,
    by: Option<Uuid>,
    name: &str,
    roles: Roles,
) -> Result<Made> {
    let token = random_token();
    let (id, expires_at): (Uuid, OffsetDateTime) = sqlx::query_as(
        "insert into invitations (organization_id, token_hash, name, treasurer, administrator,
                                  created_by, expires_at)
         values ($1, $2, $3, $4, $5, $6, now() + make_interval(days => $7))
         returning id, expires_at",
    )
    .bind(organization)
    .bind(hash(&token))
    .bind(name)
    .bind(roles.treasurer)
    .bind(roles.administrator)
    .bind(by)
    .bind(INVITATION_DAYS)
    .fetch_one(&mut *tx)
    .await?;
    let detail = json!({
        "invitation": id,
        "name": name,
        "treasurer": roles.treasurer,
        "administrator": roles.administrator,
    });
    changes::add(tx, organization, by, Kind::Invited, detail).await?;
    Ok(Made {
        id,
        url: format!("{public_url}invite/{token}"),
        expires_at,
    })
}

#[derive(Deserialize)]
struct InvitationPath {
    invitation: Uuid,
}

async fn withdraw(
    State(state): State<AppState>,
    by: Administrator,
    Path(InvitationPath { invitation }): Path<InvitationPath>,
) -> Result<StatusCode> {
    let mut tx = begin(&state, &by).await?;
    let name: Option<String> = sqlx::query_scalar(
        "delete from invitations
         where organization_id = $1 and id = $2 and used_at is null returning name",
    )
    .bind(by.organization)
    .bind(invitation)
    .fetch_optional(&mut *tx)
    .await?;
    let name = name.ok_or(Error::NotFound)?;
    note_withdrawn(&mut tx, &by, invitation, &name).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
