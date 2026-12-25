//! The way back into an organization whose administrators have all lost their
//! access: a link that is made on the server, by whoever runs it, and that
//! those in the organization are shown.

use anyhow::{Result, bail, ensure};
use sqlx::PgPool;
use url::Url;
use uuid::Uuid;

use crate::api::{Roles, line, make_invitation};

const ROLES: Roles = Roles {
    treasurer: false,
    administrator: true,
};

/// Makes a link for `name` to be an administrator of `organization`, given by
/// its name or ID, and returns what to tell of it.
pub async fn invite_administrator(
    db: &PgPool,
    public_url: &Url,
    organization: &str,
    name: &str,
) -> Result<String> {
    let Ok(name) = line("name", name, 100) else {
        bail!("who it is for must be a name of at most 100 characters");
    };
    // As names are kept.
    let organization = organization
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let found: Vec<(Uuid, String)> = sqlx::query_as(
        "select id, name from organizations
         where (id::text = lower($1) or name = $1) and withdrawn_at is null
         order by created_at, id",
    )
    .bind(&organization)
    .fetch_all(db)
    .await?;
    let (id, organization) = match &found[..] {
        [] => bail!("there is no organization \"{organization}\": give its whole name, or its ID"),
        [one] => one,
        several => {
            let ids: Vec<String> = several.iter().map(|(id, _)| id.to_string()).collect();
            bail!(
                "there are several with that name, so give the ID of one: {}",
                ids.join(", ")
            );
        }
    };
    let mut tx = db.begin().await?;
    // As by all who change who has access.
    sqlx::query("select from organizations where id = $1 for no key update")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let in_use: bool =
        sqlx::query_scalar("select exists (select from members where organization_id = $1)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    ensure!(
        in_use,
        "\"{organization}\" waits for its first administrator: make a new link for them at {public_url}ledgers"
    );
    let made = make_invitation(&mut tx, public_url, *id, None, &name, ROLES).await?;
    tx.commit().await?;
    let end = made.expires_at;
    Ok(format!(
        "{name} becomes an administrator of \"{organization}\" by signing in with this link, once,\n\
         before {} {:02}:{:02} UTC. It is shown only now, and to be sent to {name} alone:\n\n{}\n",
        end.date(),
        end.hour(),
        end.minute(),
        made.url
    ))
}
