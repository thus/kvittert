//! Signing in and out, and who a request is from.

use axum::{
    Json, Router,
    extract::{FromRequestParts, Path, Query, RawPathParams, State},
    http::{HeaderMap, header, request::Parts},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sign_in::{CallbackQuery, Provider, ProviderButton, StartQuery, hash};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    AppState,
    access::{self, Admitted, usable},
    error::{Error, Result},
    language::Language,
};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/providers", get(providers))
        .route("/auth/invitations/{token}", get(invitation))
        .route("/auth/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/auth/logout", post(logout))
}

/// The signed-in person a request is from, who has access to something: an
/// organization, or to make one.
#[derive(Clone, Debug, sqlx::FromRow)]
pub(crate) struct Viewer {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    pub(crate) email: Option<String>,
    pub(crate) provider: Provider,
    pub(crate) language: Language,
    /// Whether they may make organizations.
    pub(crate) operator: bool,
}

impl FromRequestParts<AppState> for Viewer {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        let token = state
            .sign_in
            .session(&parts.headers)
            .ok_or(Error::Unauthenticated)?;
        sqlx::query_as(
            "select u.id, u.name, u.email, u.provider, u.language,
                    u.operator_email is not null as operator
             from sessions s join users u on u.id = s.user_id
             where s.token_hash = $1 and s.expires_at > now()
                 and (u.operator_email is not null
                      or exists (select from members m where m.user_id = u.id))",
        )
        .bind(hash(token))
        .fetch_optional(&state.db)
        .await?
        .ok_or(Error::Unauthenticated)
    }
}

/// A member of the organization that a path names as `{organization}`.
/// Every handler of something of an organization takes one, or an
/// `Administrator`, and looks only within it: for anyone else, it does not
/// exist.
#[derive(Clone, Debug)]
pub(crate) struct Member {
    pub(crate) viewer: Viewer,
    pub(crate) organization: Uuid,
    pub(crate) treasurer: bool,
    pub(crate) administrator: bool,
}

impl FromRequestParts<AppState> for Member {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        let viewer = Viewer::from_request_parts(parts, state).await?;
        let params = RawPathParams::from_request_parts(parts, state)
            .await
            .map_err(|_| Error::NotFound)?;
        let organization: Uuid = params
            .iter()
            .find_map(|(name, value)| (name == "organization").then(|| value.parse().ok())?)
            .ok_or(Error::NotFound)?;
        let (treasurer, administrator) = sqlx::query_as(
            "select treasurer, administrator from members where organization_id = $1 and user_id = $2",
        )
        .bind(organization)
        .bind(viewer.id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(Error::NotFound)?;
        Ok(Self {
            viewer,
            organization,
            treasurer,
            administrator,
        })
    }
}

/// A member who may say who else is one.
#[derive(Clone, Debug)]
pub(crate) struct Administrator {
    pub(crate) id: Uuid,
    pub(crate) organization: Uuid,
}

impl FromRequestParts<AppState> for Administrator {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        let member = Member::from_request_parts(parts, state).await?;
        if member.administrator {
            Ok(Self {
                id: member.viewer.id,
                organization: member.organization,
            })
        } else {
            Err(Error::Forbidden("not_allowed"))
        }
    }
}

/// A member who keeps the accounts.
#[derive(Clone, Debug)]
pub(crate) struct Treasurer {
    pub(crate) id: Uuid,
    pub(crate) organization: Uuid,
}

impl FromRequestParts<AppState> for Treasurer {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        let member = Member::from_request_parts(parts, state).await?;
        if member.treasurer {
            Ok(Self {
                id: member.viewer.id,
                organization: member.organization,
            })
        } else {
            Err(Error::Forbidden("not_allowed"))
        }
    }
}

/// The providers one can sign in with, for the page that asks which.
async fn providers(State(state): State<AppState>) -> Json<Vec<ProviderButton>> {
    Json(state.sign_in.buttons())
}

/// What whoever has an invitation's link is told of it.
#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Offer {
    organization: String,
    /// Who it is for.
    name: String,
    /// Who made it, or none if it was made on the server.
    invited_by: Option<String>,
    treasurer: bool,
    administrator: bool,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
}

async fn invitation(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> Result<Json<Offer>> {
    sqlx::query_as(concat!(
        "select o.name as organization, i.name, u.name as invited_by, i.treasurer,
                i.administrator, i.expires_at
         from invitations i
              join organizations o on o.id = i.organization_id
              left join users u on u.id = i.created_by
         where i.token_hash = $1 and ",
        usable!()
    ))
    .bind(hash(&token))
    .fetch_optional(&state.db)
    .await?
    .map(Json)
    .ok_or(Error::NotFound)
}

#[derive(Deserialize)]
struct Invitation {
    /// The token of the one that whoever signs in is to use.
    invitation: Option<String>,
}

async fn login(
    State(state): State<AppState>,
    Query(query): Query<StartQuery>,
    Query(Invitation { invitation }): Query<Invitation>,
) -> Result<Response> {
    if let Some(token) = &invitation {
        // The cookie of the sign-in has it, and is to have room for it.
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-_".contains(&byte);
        if token.len() > 100 || !token.bytes().all(plain) {
            return Err(Error::NotFound);
        }
        // Its page asks which provider, and keeps it as one is chosen.
        if query.provider.is_none() && state.sign_in.buttons().len() > 1 {
            return Ok(Redirect::to(&format!("/invite/{token}")).into_response());
        }
    }
    state
        .sign_in
        .start(query, invitation)
        .await?
        .ok_or(Error::NotFound)
}

async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CallbackQuery>,
) -> Result<Response> {
    let arrival = match state.sign_in.arrive(&headers, query).await? {
        Ok(arrival) => arrival,
        Err(answer) => return Ok(answer),
    };
    if !arrival.is_first(&state.db).await? {
        return Ok(arrival.refuse("expired"));
    }
    let language = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| Language::from_header(value.to_str().ok()?))
        .unwrap_or_default();
    match access::admit(
        &state.db,
        &state.config,
        &arrival.identity,
        arrival.note(),
        language,
    )
    .await?
    {
        Admitted::In(token) => {
            // Not back to the invitation, which is spent.
            let to = match arrival.note() {
                Some(_) => "/",
                None => arrival.return_to(),
            };
            Ok(state.sign_in.admit(&arrival, &token, to)?)
        }
        Admitted::Refused(reason) => {
            tracing::warn!(reason, "refused a sign-in");
            Ok(arrival.refuse(reason))
        }
    }
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Result<Response> {
    let mut provider = None;
    if let Some(token) = state.sign_in.session(&headers) {
        provider = sqlx::query_scalar(
            "delete from sessions s using users u
             where s.token_hash = $1 and u.id = s.user_id returning u.provider",
        )
        .bind(hash(token))
        .fetch_optional(&state.db)
        .await?;
    }
    // Who has no session any more may yet be signed in at the provider.
    let provider = provider.unwrap_or(Provider::Oidc);
    Ok(state.sign_in.sign_out(provider).await?)
}

/// Deletes sessions and sign-ins past their time, and receipts that were never
/// recorded with anything.
pub(crate) async fn delete_expired(db: &PgPool) -> Result<()> {
    for table in [
        "delete from sessions where expires_at <= now()",
        "delete from login_callbacks where expires_at <= now()",
        "delete from receipts r where r.uploaded_at <= now() - interval '1 day'
             and not exists (select from entry_receipts e where e.receipt_id = r.id)",
    ] {
        sqlx::query(table).execute(db).await?;
    }
    Ok(())
}
