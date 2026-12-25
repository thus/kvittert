//! What is done in an organization, by whom, which is kept for good.

use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::Result;

#[derive(Clone, Copy, Debug, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub(crate) enum Kind {
    OrganizationMade,
    OrganizationRenamed,
    OrganizationWithdrawn,
    Invited,
    InvitationWithdrawn,
    Joined,
    RolesChanged,
    MemberRemoved,
    SettingsChanged,
    AccountMade,
    AccountChanged,
    AccountDeleted,
    CategoryMade,
    CategoryChanged,
    CategoryDeleted,
    ActivityMade,
    ActivityChanged,
    ActivityDeleted,
    EntryPosted,
    EntryReversed,
    EntryReworded,
    ReceiptsAdded,
    BankImported,
    BankImportUndone,
    BankLineLinked,
    BankLineUnlinked,
    BankLineSkipped,
    YearClosed,
    YearOpened,
    BudgetSet,
}

/// Adds what `user` does, or none on the server, in the transaction that does it.
pub(crate) async fn add(
    tx: &mut PgConnection,
    organization: Uuid,
    user: impl Into<Option<Uuid>>,
    kind: Kind,
    detail: Value,
) -> Result<()> {
    sqlx::query(
        "insert into changes (organization_id, user_id, kind, detail) values ($1, $2, $3, $4)",
    )
    .bind(organization)
    .bind(user.into())
    .bind(kind)
    .bind(detail)
    .execute(tx)
    .await?;
    Ok(())
}
