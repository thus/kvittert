//! Transactions from the bank's files, which the browser reads, and what
//! records each.

use std::{
    collections::{HashMap, HashSet},
    ops::RangeInclusive,
};

use axum::{
    Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    routing::{delete, get, put},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, types::Json as Sql};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{
    Json, Path,
    books::{MOST, bank_number, begin, check_account},
    entries::Reference,
    line,
};
use crate::{
    AppState,
    auth::{Member, Treasurer},
    changes::{self, Kind},
    error::{Error, Result},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/organizations/{organization}/bank",
            get(show)
                .post(import)
                .layer(DefaultBodyLimit::max(4 * 1024 * 1024)),
        )
        .route("/organizations/{organization}/bank/{id}", put(change))
        .route(
            "/organizations/{organization}/bank/imports/{id}",
            delete(undo),
        )
}

const MAX_LINES: usize = 10_000;

#[derive(Serialize)]
struct Bank {
    lines: Vec<BankLine>,
    imports: Vec<Import>,
}

#[derive(Serialize, sqlx::FromRow)]
struct BankLine {
    id: Uuid,
    account: Uuid,
    day: Date,
    description: String,
    amount: i64,
    entry: Option<Sql<Reference>>,
    skipped: bool,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Import {
    id: Uuid,
    account: Uuid,
    file: String,
    lines: i64,
    /// Whether any of its lines is recorded, so that it cannot be undone.
    used: bool,
    imported_by: String,
    #[serde(with = "time::serde::rfc3339")]
    imported_at: OffsetDateTime,
    balance: Option<Sql<Balance>>,
}

/// What the bank says there is on an account at the end of a day.
#[derive(Clone, Copy, Deserialize, Serialize)]
struct Balance {
    day: Date,
    amount: i64,
}

/// All transactions, the latest first, and the files they came in.
async fn show(State(state): State<AppState>, by: Member) -> Result<Json<Bank>> {
    let lines = sqlx::query_as(
        "select b.id, b.account_id as account, b.day, b.description, b.amount, b.skipped,
                case when e.id is not null
                     then jsonb_build_object('id', e.id, 'number', e.number) end as entry
         from bank_lines b
              join bank_imports i on i.id = b.import_id
              left join entries e on e.id = b.entry_id
         where b.organization_id = $1
         order by b.day desc, i.imported_at desc, b.position",
    )
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    let imports = sqlx::query_as(
        "select i.id, i.account_id as account, i.file, u.name as imported_by, i.imported_at,
                count(b.id) as lines, coalesce(bool_or(b.entry_id is not null), false) as used,
                case when i.balance is not null
                     then jsonb_build_object('day', i.balance_day, 'amount', i.balance)
                     end as balance
         from bank_imports i
              join users u on u.id = i.imported_by
              left join bank_lines b on b.import_id = i.id
         where i.organization_id = $1
         group by i.id, u.name
         order by i.imported_at desc",
    )
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(Bank { lines, imports }))
}

#[derive(Deserialize)]
struct NewImport {
    /// The name of the file.
    file: String,
    /// What it has of each account.
    accounts: Vec<OfAccount>,
}

#[derive(Deserialize)]
struct OfAccount {
    account: Uuid,
    /// The number of the account in the bank, if the file has it.
    number: Option<String>,
    /// What there is after the last of `lines`, if one knows.
    balance: Option<Balance>,
    /// Whether someone wrote `balance`, and the file does not tell.
    #[serde(default)]
    written: bool,
    lines: Vec<NewLine>,
}

#[derive(Deserialize)]
struct NewLine {
    day: Date,
    description: String,
    amount: i64,
}

#[derive(Default, Serialize)]
struct Imported {
    added: usize,
    /// Those that were there from before.
    known: usize,
    /// Those from before the accounts begin.
    early: usize,
    /// Those of a day that is to come, which a later file has.
    later: usize,
}

/// Adds the lines that are not there. They have no ID, but as many as are
/// alike in the file are alike in the bank, so that files may overlap, and
/// the same one be sent again. A file of several accounts is added in whole
/// or not at all.
async fn import(
    State(state): State<AppState>,
    by: Treasurer,
    Json(new): Json<NewImport>,
) -> Result<(StatusCode, Json<Imported>)> {
    let file = line("file", &new.file, 200)?;
    let count: usize = new.accounts.iter().map(|each| each.lines.len()).sum();
    if count > MAX_LINES || new.accounts.is_empty() {
        return Err(Error::invalid("lines", "too_many_lines"));
    }
    let mut accounts = HashSet::new();
    if !new
        .accounts
        .iter()
        .all(|each| accounts.insert(each.account))
    {
        return Err(Error::invalid("account", "other_account"));
    }
    let parts = new
        .accounts
        .into_iter()
        .map(check)
        .collect::<Result<Vec<_>>>()?;
    let mut tx = begin(&state, &by).await?;
    let (begins, today): (Date, Date) = sqlx::query_as(
        "select begins, (now() at time zone 'Europe/Oslo')::date from organizations where id = $1",
    )
    .bind(by.organization)
    .fetch_one(&mut *tx)
    .await?;
    let mut all = Imported::default();
    let mut status = StatusCode::OK;
    for part in parts {
        let (outcome, kept) = add(&mut tx, &by, &file, begins..=today, part).await?;
        all.added += outcome.added;
        all.known += outcome.known;
        all.early += outcome.early;
        all.later += outcome.later;
        if kept {
            status = StatusCode::CREATED;
        }
    }
    tx.commit().await?;
    Ok((status, Json(all)))
}

/// `new` as it is kept, if it makes sense by itself.
fn check(new: OfAccount) -> Result<OfAccount> {
    if new.lines.is_empty() {
        return Err(Error::invalid("lines", "too_many_lines"));
    }
    if new
        .balance
        .is_some_and(|balance| !(-MOST..=MOST).contains(&balance.amount))
    {
        return Err(Error::invalid("balance", "not_an_amount"));
    }
    let number = new.number.as_deref().map(bank_number).transpose()?;
    let mut lines = Vec::with_capacity(new.lines.len());
    for new in new.lines {
        if new.amount == 0 || !(-MOST..=MOST).contains(&new.amount) {
            return Err(Error::invalid("lines", "not_an_amount"));
        }
        lines.push(NewLine {
            description: line("lines", &new.description, 500)?,
            ..new
        });
    }
    Ok(OfAccount {
        number,
        lines,
        ..new
    })
}

/// Adds what `file` has of one account, and tells whether there was anything
/// to keep.
async fn add(
    tx: &mut PgConnection,
    by: &Treasurer,
    file: &str,
    days: RangeInclusive<Date>,
    new: OfAccount,
) -> Result<(Imported, bool)> {
    check_account(tx, by.organization, new.account).await?;
    let given = match new.number {
        Some(number) => know_number(tx, by, new.account, number).await?,
        None => None,
    };
    let mut lines = new.lines;
    let mut outcome = Imported {
        early: lines.iter().filter(|line| line.day < *days.start()).count(),
        later: lines.iter().filter(|line| line.day > *days.end()).count(),
        ..Imported::default()
    };
    lines.retain(|line| days.contains(&line.day));
    let before = lines.len();
    retain_new(tx, new.account, &mut lines).await?;
    outcome.added = lines.len();
    outcome.known = before - lines.len();
    // What someone writes takes the place of what was there.
    let old = lines.is_empty() && !new.written;
    let balance = match new.balance {
        Some(balance)
            if days.contains(&balance.day) && !is_told(tx, new.account, balance, old).await? =>
        {
            Some(balance)
        }
        _ => None,
    };
    if lines.is_empty() && balance.is_none() {
        return Ok((outcome, false));
    }

    let id: Uuid = sqlx::query_scalar(
        "insert into bank_imports (organization_id, account_id, file, imported_by, balance, balance_day,
                                   bank_number)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(by.organization)
    .bind(new.account)
    .bind(file)
    .bind(by.id)
    .bind(balance.map(|balance| balance.amount))
    .bind(balance.map(|balance| balance.day))
    .bind(given)
    .fetch_one(&mut *tx)
    .await?;
    let (days, rest): (Vec<Date>, Vec<(String, i64)>) = lines
        .into_iter()
        .map(|line| (line.day, (line.description, line.amount)))
        .unzip();
    let (descriptions, amounts): (Vec<String>, Vec<i64>) = rest.into_iter().unzip();
    sqlx::query(
        "insert into bank_lines (organization_id, import_id, account_id, position, day,
                                 description, amount)
         select $1, $2, $3, new.position, new.day, new.description, new.amount
         from unnest($4::date[], $5::text[], $6::bigint[])
              with ordinality as new (day, description, amount, position)",
    )
    .bind(by.organization)
    .bind(id)
    .bind(new.account)
    .bind(&days)
    .bind(&descriptions)
    .bind(&amounts)
    .execute(&mut *tx)
    .await?;
    let detail = json!({ "id": id, "account": new.account, "file": file, "lines": outcome.added });
    changes::add(tx, by.organization, by.id, Kind::BankImported, detail).await?;
    Ok((outcome, true))
}

/// Keeps `number` as that of `account`, unless it has another, or another has
/// it: then the file is not of `account`. Returns it if it is new.
async fn know_number(
    tx: &mut PgConnection,
    by: &Treasurer,
    account: Uuid,
    number: String,
) -> Result<Option<String>> {
    let (known, can, elsewhere): (Option<String>, bool, bool) = sqlx::query_as(
        "select bank_number, kind in ('bank', 'savings'),
                exists (select from accounts o
                        where o.organization_id = a.organization_id and o.id <> a.id
                            and o.bank_number = $2)
         from accounts a where id = $1",
    )
    .bind(account)
    .bind(&number)
    .fetch_one(&mut *tx)
    .await?;
    if elsewhere || known.as_ref().is_some_and(|known| *known != number) {
        return Err(Error::invalid("account", "other_account"));
    }
    if known.is_some() || !can {
        return Ok(None);
    }
    sqlx::query("update accounts set bank_number = $2 where id = $1")
        .bind(account)
        .bind(&number)
        .execute(&mut *tx)
        .await?;
    let detail = json!({ "id": account, "bankNumber": number });
    changes::add(tx, by.organization, by.id, Kind::AccountChanged, detail).await?;
    Ok(Some(number))
}

/// Whether the latest that is known of the day is `balance`, or later than it:
/// a file with nothing new (`old`) may be from earlier that day.
async fn is_told(
    tx: &mut PgConnection,
    account: Uuid,
    balance: Balance,
    old: bool,
) -> Result<bool> {
    let known: Option<i64> = sqlx::query_scalar(
        "select balance from bank_imports where account_id = $1 and balance_day = $2
         order by imported_at desc limit 1",
    )
    .bind(account)
    .bind(balance.day)
    .fetch_optional(tx)
    .await?;
    Ok(known.is_some_and(|known| old || known == balance.amount))
}

/// Leaves in `lines` those that `account` does not have, counting those that
/// are alike.
async fn retain_new(tx: &mut PgConnection, account: Uuid, lines: &mut Vec<NewLine>) -> Result<()> {
    let there: Vec<(Date, String, i64)> =
        sqlx::query_as("select day, description, amount from bank_lines where account_id = $1")
            .bind(account)
            .fetch_all(tx)
            .await?;
    let mut there = there.into_iter().fold(HashMap::new(), |mut counts, key| {
        *counts.entry(key).or_insert(0_usize) += 1;
        counts
    });
    lines.retain(|line| {
        let key = (line.day, line.description.clone(), line.amount);
        match there.get_mut(&key) {
            Some(left) if *left > 0 => {
                *left -= 1;
                false
            }
            _ => true,
        }
    });
    Ok(())
}

#[derive(Deserialize)]
struct Item {
    id: Uuid,
}

/// Takes back a file, such as one of another account.
async fn undo(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Item { id }): Path<Item>,
) -> Result<StatusCode> {
    let mut tx = begin(&state, &by).await?;
    let used: bool = sqlx::query_scalar(
        "select exists (select from bank_lines where import_id = i.id and entry_id is not null)
         from bank_imports i where organization_id = $1 and id = $2",
    )
    .bind(by.organization)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    if used {
        return Err(Error::Conflict("lines_recorded"));
    }
    let (file, account, number): (String, Uuid, Option<String>) = sqlx::query_as(
        "delete from bank_imports where id = $1 returning file, account_id, bank_number",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    // The number may be that of another account. The next file tells it anew.
    let taken =
        sqlx::query("update accounts set bank_number = null where id = $1 and bank_number = $2")
            .bind(account)
            .bind(&number)
            .execute(&mut *tx)
            .await?;
    if taken.rows_affected() > 0 {
        let detail = json!({ "id": account, "bankNumber": null });
        changes::add(
            &mut tx,
            by.organization,
            by.id,
            Kind::AccountChanged,
            detail,
        )
        .await?;
    }
    let detail = json!({ "id": id, "file": file });
    changes::add(
        &mut tx,
        by.organization,
        by.id,
        Kind::BankImportUndone,
        detail,
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// What is to become of a line: recorded by `entry`, set aside, or neither.
#[derive(Deserialize)]
struct Change {
    entry: Option<Uuid>,
    skipped: bool,
}

async fn change(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Item { id }): Path<Item>,
    Json(new): Json<Change>,
) -> Result<StatusCode> {
    if new.entry.is_some() && new.skipped {
        return Err(Error::invalid("skipped", "is_recorded"));
    }
    let mut tx = begin(&state, &by).await?;
    let (entry, skipped): (Option<Uuid>, bool) = sqlx::query_as(
        "select entry_id, skipped from bank_lines where organization_id = $1 and id = $2",
    )
    .bind(by.organization)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    if (entry, skipped) == (new.entry, new.skipped) {
        return Ok(StatusCode::NO_CONTENT);
    }
    if entry.is_some() && (new.entry.is_some() || new.skipped) {
        // Someone else has recorded it meanwhile.
        return Err(Error::Conflict("already_linked"));
    }
    sqlx::query("update bank_lines set entry_id = null, skipped = $2 where id = $1")
        .bind(id)
        .bind(new.skipped)
        .execute(&mut *tx)
        .await?;
    if let Some(entry) = new.entry {
        link(&mut tx, &by, id, entry).await?;
    } else {
        let kind = if new.skipped {
            Kind::BankLineSkipped
        } else {
            Kind::BankLineUnlinked
        };
        let detail = json!({ "line": id, "entry": entry });
        changes::add(&mut tx, by.organization, by.id, kind, detail).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Refuses what `line` tells if a transfer between `accounts` that it may be
/// of is there, as from the file of the other.
pub(super) async fn check_not_moved(
    tx: &mut PgConnection,
    organization: Uuid,
    line: Uuid,
    accounts: [Uuid; 2],
) -> Result<()> {
    let there: bool = sqlx::query_scalar(
        "select exists (
             select from bank_lines b
                  join postings p on p.account_id = b.account_id and p.amount = b.amount
                  join entries e on e.id = p.entry_id
                  join postings o on o.entry_id = e.id and o.account_id <> b.account_id
             where b.organization_id = $1 and b.id = $2 and e.kind = 'transfer'
                 and o.account_id = any($3)
                 -- One of a closed year is recorded as the next begins.
                 and least(abs(e.day - b.day), abs(e.day - greatest(b.day, (
                     select max(last_day) + 1 from closed_years
                     where organization_id = $1)))) <= 7
                 and not exists (select from entries x where x.reverses = e.id)
                 and not exists (select from bank_lines l
                                 where l.entry_id = e.id and l.account_id = b.account_id))",
    )
    .bind(organization)
    .bind(line)
    .bind(accounts)
    .fetch_one(tx)
    .await?;
    if there {
        Err(Error::Conflict("already_moved"))
    } else {
        Ok(())
    }
}

/// Has `entry` be what records `line`, which is of as much on the same
/// account.
pub(super) async fn link(
    tx: &mut PgConnection,
    by: &Treasurer,
    line: Uuid,
    entry: Uuid,
) -> Result<()> {
    let free: bool = sqlx::query_scalar(
        "select entry_id is null and not skipped from bank_lines
         where organization_id = $1 and id = $2",
    )
    .bind(by.organization)
    .bind(line)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    if !free {
        return Err(Error::Conflict("already_linked"));
    }
    if !link_if_same(&mut *tx, by.organization, line, entry).await? {
        return Err(Error::invalid("entry", "not_as_bank"));
    }
    let detail = json!({ "line": line, "entry": entry });
    changes::add(tx, by.organization, by.id, Kind::BankLineLinked, detail).await
}

/// As `link`, if `entry` stands, has no line of that account, and is of as
/// much on it. Whether it is linked.
pub(super) async fn link_if_same(
    tx: &mut PgConnection,
    organization: Uuid,
    line: Uuid,
    entry: Uuid,
) -> Result<bool> {
    let linked = sqlx::query(
        "update bank_lines b set entry_id = e.id
         from entries e join postings p on p.entry_id = e.id
         where b.organization_id = $1 and b.id = $2 and e.organization_id = $1 and e.id = $3
             and p.account_id = b.account_id and p.amount = b.amount
             and e.kind <> 'reversal'
             and not exists (select from entries x where x.reverses = e.id)
             and not exists (select from bank_lines o
                             where o.entry_id = e.id and o.account_id = b.account_id)",
    )
    .bind(organization)
    .bind(line)
    .bind(entry)
    .execute(tx)
    .await?;
    Ok(linked.rows_affected() == 1)
}

/// Has nothing of the bank be recorded by `entry`, and returns what was.
pub(super) async fn unlink(tx: &mut PgConnection, entry: Uuid) -> Result<Vec<Uuid>> {
    let lines = sqlx::query_scalar(
        "update bank_lines set entry_id = null where entry_id = $1 returning id",
    )
    .bind(entry)
    .fetch_all(tx)
    .await?;
    Ok(lines)
}
