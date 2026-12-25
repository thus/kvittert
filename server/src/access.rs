//! Who is let in as they sign in: members, those with an invitation, and
//! those whose email the configuration names, who can make organizations.
//! Anyone else is turned away, and nothing is kept of them.

use std::time::Duration;

use serde_json::json;
use sign_in::{Identity, hash, random_token};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    changes::{self, Kind},
    config::Config,
    error::Result,
    language::Language,
};

/// Whether the invitation `i` can be used, in SQL. One to be the first of an
/// organization is good only while who made it may make organizations: they are
/// no member of it, for it to be withdrawn as they are removed.
macro_rules! usable {
    () => {
        "(i.used_at is null and i.expires_at > now()
          and (exists (select from members m where m.organization_id = i.organization_id)
               or exists (select from users u
                          where u.id = i.created_by and u.operator_email is not null)))"
    };
}
pub(crate) use usable;

/// What came of a sign-in.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Admitted {
    /// With the new session's token.
    In(String),
    /// Why not, for the page that tells it.
    Refused(&'static str),
}

#[derive(sqlx::FromRow)]
struct Invitation {
    id: Uuid,
    organization_id: Uuid,
    treasurer: bool,
    administrator: bool,
    /// Whether it was made on the server.
    by_server: bool,
}

/// Lets `identity` in, if they are someone who is, and has them use the
/// invitation of `token`, if they came by one. `language` is for who is new.
pub(crate) async fn admit(
    db: &PgPool,
    config: &Config,
    identity: &Identity,
    token: Option<&str>,
    language: Language,
) -> Result<Admitted> {
    let mut tx = db.begin().await?;
    let operator_email = identity.listed(&config.operator_emails);
    let invitation = match token {
        Some(token) => take(&mut tx, token).await?,
        None => None,
    };
    // Locked, for a session not to start as `remove` ends them.
    let known: Option<Uuid> = sqlx::query_scalar(
        "select id from users where issuer = $1 and subject = $2 for no key update",
    )
    .bind(&identity.issuer)
    .bind(&identity.subject)
    .fetch_optional(&mut *tx)
    .await?;
    let member: bool = sqlx::query_scalar("select exists (select from members where user_id = $1)")
        .bind(known)
        .fetch_one(&mut *tx)
        .await?;
    if operator_email.is_none() && invitation.is_none() && !member {
        if let Some(user) = known {
            forget(&mut tx, user).await?;
            tx.commit().await?;
        }
        return Ok(Admitted::Refused(if token.is_some() {
            "invitation_gone"
        } else {
            "no_access"
        }));
    }
    let user: Uuid = sqlx::query_scalar(
        "insert into users (issuer, subject, provider, name, email, email_verified, language,
                            operator_email)
         values ($1, $2, $3, $4, $5, $6, $7, $8)
         on conflict (issuer, subject) do update
            set name = excluded.name, email = coalesce(excluded.email, users.email),
                email_verified = case when excluded.email is null then users.email_verified
                                      else excluded.email_verified end,
                operator_email = excluded.operator_email, last_login_at = now()
         returning id",
    )
    .bind(&identity.issuer)
    .bind(&identity.subject)
    .bind(identity.provider)
    .bind(&identity.name)
    .bind(&identity.email)
    .bind(identity.email_verified)
    .bind(language)
    .bind(operator_email)
    .fetch_one(&mut *tx)
    .await?;
    if !member && operator_email.is_none() {
        // Of a time before, when they had access.
        forget(&mut tx, user).await?;
    }
    if let Some(invitation) = invitation {
        accept(&mut tx, user, &invitation).await?;
    }
    let token = start_session(&mut tx, user, config.session_lifetime).await?;
    tx.commit().await?;
    Ok(Admitted::In(token))
}

/// The invitation of `token`, if it can be used, for nobody else to use or
/// withdraw meanwhile. Its organization is locked before it, as by all who
/// change who has access, for none to wait for each other.
async fn take(tx: &mut PgConnection, token: &str) -> Result<Option<Invitation>> {
    sqlx::query(
        "select from organizations
         where id = (select organization_id from invitations where token_hash = $1)
         for no key update",
    )
    .bind(hash(token))
    .execute(&mut *tx)
    .await?;
    let invitation = sqlx::query_as(concat!(
        "select i.id, i.organization_id, i.treasurer, i.administrator,
                i.created_by is null as by_server
             from invitations i where i.token_hash = $1 and ",
        usable!()
    ))
    .bind(hash(token))
    .fetch_optional(tx)
    .await?;
    Ok(invitation)
}

/// Ends all that is left to someone who is let in no longer.
async fn forget(tx: &mut PgConnection, user: Uuid) -> Result<()> {
    sqlx::query("update users set operator_email = null where id = $1")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    sqlx::query("delete from sessions where user_id = $1")
        .bind(user)
        .execute(tx)
        .await?;
    Ok(())
}

/// Makes `user` a member. Who is one already stays as they are, and the
/// invitation unused, for whom it was meant; but for one made on the server,
/// which makes a member an administrator, as when no other is left.
async fn accept(tx: &mut PgConnection, user: Uuid, invitation: &Invitation) -> Result<()> {
    let joined = sqlx::query(
        "insert into members (organization_id, user_id, treasurer, administrator)
         values ($1, $2, $3, $4) on conflict do nothing",
    )
    .bind(invitation.organization_id)
    .bind(user)
    .bind(invitation.treasurer)
    .bind(invitation.administrator)
    .execute(&mut *tx)
    .await?;
    let joined = joined.rows_affected() == 1;
    let mut treasurer = invitation.treasurer;
    if !joined {
        let raised: Option<bool> = sqlx::query_scalar(
            "update members set administrator = true
             where organization_id = $1 and user_id = $2 and not administrator and $3
             returning treasurer",
        )
        .bind(invitation.organization_id)
        .bind(user)
        .bind(invitation.by_server)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(is) = raised else { return Ok(()) };
        treasurer = is;
    }
    sqlx::query("update invitations set used_by = $2, used_at = now() where id = $1")
        .bind(invitation.id)
        .bind(user)
        .execute(&mut *tx)
        .await?;
    let detail = json!({
        "invitation": invitation.id,
        "user": user,
        "treasurer": treasurer,
        "administrator": invitation.administrator,
    });
    let kind = if joined {
        Kind::Joined
    } else {
        Kind::RolesChanged
    };
    changes::add(tx, invitation.organization_id, user, kind, detail).await
}

/// Starts a session, and returns its cookie's value.
async fn start_session(db: &mut PgConnection, user: Uuid, lifetime: Duration) -> Result<String> {
    let token = random_token();
    sqlx::query(
        "insert into sessions (token_hash, user_id, expires_at)
         values ($1, $2, now() + make_interval(secs => $3))",
    )
    .bind(hash(&token))
    .bind(user)
    .bind(lifetime.as_secs_f64())
    .execute(db)
    .await?;
    Ok(token)
}

/// Takes the right to make organizations from those whose email the
/// configuration no longer names, as the server starts.
pub async fn forget_operators(db: &PgPool, operator_emails: &[String]) -> Result<()> {
    sqlx::query(
        "update users set operator_email = null
         where operator_email is not null and operator_email <> all ($1)",
    )
    .bind(operator_emails)
    .execute(db)
    .await?;
    Ok(())
}
