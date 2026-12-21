//! What has come in and gone out. An entry is never changed: it is reversed,
//! and what corrects it is recorded as another.

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, PgConnection, types::Json as Sql};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{
    Json, Path, Query,
    books::{Direction, MOST, begin},
    line, optional_line,
    receipts::{self, Receipt},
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
            "/organizations/{organization}/entries",
            get(list).post(record),
        )
        .route("/organizations/{organization}/entries/{entry}", get(show))
        .route(
            "/organizations/{organization}/entries/{entry}/reversal",
            post(reverse),
        )
        .route(
            "/organizations/{organization}/entries/{entry}/receipts",
            post(add_receipts),
        )
}

const MAX_LINES: usize = 50;

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: Uuid,
    number: i32,
    /// `income`, `expense` or `reversal`.
    kind: String,
    day: Date,
    description: String,
    party: Option<String>,
    no_receipt: Option<String>,
    reason: Option<String>,
    account: Uuid,
    /// What it does to the account: less than nothing for what is paid.
    total: i64,
    lines: Sql<Vec<Line>>,
    receipts: Sql<Vec<Receipt>>,
    /// Other entries this one is about, and those about it.
    reverses: Option<Sql<Reference>>,
    reversed_by: Option<Sql<Reference>>,
    corrects: Option<Sql<Reference>>,
    corrected_by: Option<Sql<Reference>>,
    recorded_by: String,
    #[serde(with = "time::serde::rfc3339")]
    recorded_at: OffsetDateTime,
}

/// A part of the total.
#[derive(Deserialize, Serialize)]
struct Line {
    category: Uuid,
    event: Option<Uuid>,
    amount: i64,
}

#[derive(Deserialize, Serialize)]
struct Reference {
    id: Uuid,
    number: i32,
}

/// Entries as they are told, of `organization_id = $1` and what `and` adds.
fn select(and: &str) -> AssertSqlSafe<String> {
    let reference = |of: &str| {
        format!(
            "(select jsonb_build_object('id', x.id, 'number', x.number) from entries x where {of})"
        )
    };
    AssertSqlSafe(format!(
        "select e.id, e.number, e.kind, e.day, e.description, e.party, e.no_receipt, e.reason,
                a.account_id as account, a.amount as total,
                (select jsonb_agg(jsonb_build_object('category', p.category_id,
                                                     'event', p.event_id,
                                                     'amount', -p.amount) order by p.line)
                 from postings p
                 where p.entry_id = e.id and p.category_id is not null) as lines,
                (select coalesce(jsonb_agg(jsonb_build_object('id', r.id, 'name', r.name,
                                                              'mediaType', r.media_type,
                                                              'size', r.size)
                                           order by er.position), '[]')
                 from entry_receipts er join receipts r on r.id = er.receipt_id
                 where er.entry_id = e.id) as receipts,
                {} as reverses, {} as reversed_by, {} as corrects, {} as corrected_by,
                u.name as recorded_by, e.created_at as recorded_at
         from entries e
              join postings a on a.entry_id = e.id and a.account_id is not null
              join users u on u.id = e.created_by
         where e.organization_id = $1 and {and}
         order by e.day desc, e.number desc",
        reference("x.id = e.reverses"),
        reference("x.reverses = e.id"),
        reference("x.id = e.corrects"),
        reference("x.corrects = e.id"),
    ))
}

#[derive(Deserialize)]
struct Which {
    /// The year that begins in this one; all without it.
    year: Option<i32>,
}

async fn list(
    State(state): State<AppState>,
    by: Member,
    Query(Which { year }): Query<Which>,
) -> Result<Json<Vec<Entry>>> {
    if year.is_some_and(|year| !(2000..=2100).contains(&year)) {
        return Err(Error::NotFound);
    }
    let of_year = "($2::integer is null or exists (
        select from organizations o
        where o.id = $1 and e.day >= make_date($2, extract(month from o.begins)::integer, 1)
            and e.day < make_date($2 + 1, extract(month from o.begins)::integer, 1)))";
    let entries = sqlx::query_as(select(of_year))
        .bind(by.organization)
        .bind(year)
        .fetch_all(&state.db)
        .await?;
    Ok(Json(entries))
}

#[derive(Deserialize)]
struct EntryPath {
    entry: Uuid,
}

async fn show(
    State(state): State<AppState>,
    by: Member,
    Path(EntryPath { entry }): Path<EntryPath>,
) -> Result<Json<Entry>> {
    sqlx::query_as(select("e.id = $2"))
        .bind(by.organization)
        .bind(entry)
        .fetch_optional(&state.db)
        .await?
        .map(Json)
        .ok_or(Error::NotFound)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewEntry {
    /// Made by who asks, so that asking twice records it once.
    id: Uuid,
    kind: Direction,
    day: Date,
    description: String,
    party: Option<String>,
    no_receipt: Option<String>,
    account: Uuid,
    /// Each of more than nothing, whichever way the money goes.
    lines: Vec<Line>,
    receipts: Vec<Uuid>,
    /// The one that is reversed, as this is what it should have been.
    corrects: Option<Uuid>,
}

#[derive(Serialize)]
struct Recorded {
    id: Uuid,
    number: i32,
}

async fn record(
    State(state): State<AppState>,
    by: Treasurer,
    Json(mut new): Json<NewEntry>,
) -> Result<(StatusCode, Json<Recorded>)> {
    // As they are recorded.
    new.description = line("description", &new.description, 200)?;
    new.party = optional_line("party", new.party.as_deref(), 100)?;
    new.no_receipt = if new.receipts.is_empty() && new.kind == Direction::Expense {
        let why = new.no_receipt.as_deref().unwrap_or_default();
        Some(line("noReceipt", why, 200)?)
    } else {
        None
    };
    let total = check_lines(&new.lines)?;

    let mut tx = begin(&state, &by).await?;
    if let Some(entry) = recorded(&mut tx, &by, new.id).await? {
        let same = is_same(&mut tx, &entry, &new).await?;
        return again(&entry, same);
    }
    check_day(&mut tx, by.organization, new.day).await?;
    check_known(&mut tx, by.organization, &new).await?;
    if let Some(wrong) = new.corrects {
        let reversal = Reversal {
            id: Uuid::nil(),
            reason: None,
        };
        make_reversal(&mut tx, &by, wrong, &reversal).await?;
    }
    let number = next_number(&mut tx, by.organization).await?;
    sqlx::query(
        "insert into entries (id, organization_id, number, kind, day, description, party,
                              no_receipt, corrects, created_by)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(new.id)
    .bind(by.organization)
    .bind(number)
    .bind(new.kind)
    .bind(new.day)
    .bind(&new.description)
    .bind(&new.party)
    .bind(&new.no_receipt)
    .bind(new.corrects)
    .bind(by.id)
    .execute(&mut *tx)
    .await?;
    let out = match new.kind {
        Direction::Income => -1,
        Direction::Expense => 1,
    };
    sqlx::query(
        "insert into postings (entry_id, organization_id, line, account_id, amount)
         values ($1, $2, 0, $3, $4)",
    )
    .bind(new.id)
    .bind(by.organization)
    .bind(new.account)
    .bind(-out * total)
    .execute(&mut *tx)
    .await?;
    for (number, line) in (1_i16..).zip(&new.lines) {
        sqlx::query(
            "insert into postings (entry_id, organization_id, line, category_id, event_id, amount)
             values ($1, $2, $3, $4, $5, $6)",
        )
        .bind(new.id)
        .bind(by.organization)
        .bind(number)
        .bind(line.category)
        .bind(line.event)
        .bind(out * line.amount)
        .execute(&mut *tx)
        .await?;
    }
    receipts::attach(&mut tx, by.organization, new.id, &new.receipts).await?;
    let detail = json!({
        "entry": new.id,
        "number": number,
        "corrects": new.corrects,
        "receipts": new.receipts,
    });
    changes::add(&mut tx, by.organization, by.id, Kind::EntryPosted, detail).await?;
    tx.commit().await?;
    let recorded = Recorded { id: new.id, number };
    Ok((StatusCode::CREATED, Json(recorded)))
}

/// What `lines` add up to.
fn check_lines(lines: &[Line]) -> Result<i64> {
    if lines.is_empty() || lines.len() > MAX_LINES {
        return Err(Error::invalid("lines", "too_many"));
    }
    let mut total = 0;
    for line in lines {
        // Each is little enough for all of them not to be too much to add.
        if !(1..=MOST).contains(&line.amount) {
            return Err(Error::invalid("lines", "not_an_amount"));
        }
        total += line.amount;
    }
    if total > MOST {
        return Err(Error::invalid("lines", "not_an_amount"));
    }
    Ok(total)
}

/// The entry of `id`, if it is recorded already: of the organization alone.
async fn recorded(tx: &mut PgConnection, by: &Treasurer, id: Uuid) -> Result<Option<Entry>> {
    let known: Option<Uuid> =
        sqlx::query_scalar("select organization_id from entries where id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    match known {
        None => Ok(None),
        Some(organization) if organization == by.organization => {
            let entry = sqlx::query_as(select("e.id = $2"))
                .bind(organization)
                .bind(id)
                .fetch_one(tx)
                .await?;
            Ok(Some(entry))
        }
        Some(_) => Err(Error::NotFound),
    }
}

/// An entry that is sent again is answered as the first time, if it is `same`.
/// If it was changed meanwhile, what is recorded is not what is asked for.
fn again(entry: &Entry, same: bool) -> Result<(StatusCode, Json<Recorded>)> {
    if !same {
        return Err(Error::Conflict("already_recorded"));
    }
    let recorded = Recorded {
        id: entry.id,
        number: entry.number,
    };
    Ok((StatusCode::OK, Json(recorded)))
}

/// Whether `entry` is what `new` asks for. Its receipts were noted as it was
/// recorded, as more may have been added.
async fn is_same(tx: &mut PgConnection, entry: &Entry, new: &NewEntry) -> Result<bool> {
    let receipts: Option<Sql<Vec<Uuid>>> = sqlx::query_scalar(
        "select detail -> 'receipts' from changes
         where kind = 'entry_posted' and detail ->> 'entry' = $1::text and detail ? 'receipts'",
    )
    .bind(entry.id)
    .fetch_optional(tx)
    .await?;
    let kind = match new.kind {
        Direction::Income => "income",
        Direction::Expense => "expense",
    };
    let lines = entry.lines.iter().zip(&new.lines).all(|(old, new)| {
        old.category == new.category
            && old.event == new.event
            && old.amount.abs() == new.amount.abs()
    });
    Ok(entry.kind == kind
        && entry.day == new.day
        && entry.description == new.description
        && entry.party == new.party
        && entry.no_receipt == new.no_receipt
        && entry.account == new.account
        && entry.corrects.as_ref().map(|corrected| corrected.id) == new.corrects
        && entry.lines.len() == new.lines.len()
        && lines
        && receipts.is_some_and(|receipts| receipts.0 == new.receipts))
}

async fn check_day(tx: &mut PgConnection, organization: Uuid, day: Date) -> Result<()> {
    let (early, late): (bool, bool) = sqlx::query_as(
        "select $2 < begins, $2 > (now() at time zone 'Europe/Oslo')::date
         from organizations where id = $1",
    )
    .bind(organization)
    .bind(day)
    .fetch_one(tx)
    .await?;
    if early {
        Err(Error::invalid("day", "before_start"))
    } else if late {
        Err(Error::invalid("day", "in_future"))
    } else {
        Ok(())
    }
}

/// Whether what `new` is recorded with is of the organization, and its
/// categories of the way the money goes.
async fn check_known(tx: &mut PgConnection, organization: Uuid, new: &NewEntry) -> Result<()> {
    let categories: Vec<Uuid> = new.lines.iter().map(|line| line.category).collect();
    let events: Vec<Uuid> = new.lines.iter().filter_map(|line| line.event).collect();
    let (account, category, event): (bool, bool, bool) = sqlx::query_as(
        "select exists (select from accounts where organization_id = $1 and id = $2),
                not exists (select from unnest($3::uuid[]) as asked (id)
                            where not exists (select from categories c
                                              where c.organization_id = $1 and c.id = asked.id
                                                  and c.kind = $4)),
                not exists (select from unnest($5::uuid[]) as asked (id)
                            where not exists (select from events e
                                              where e.organization_id = $1 and e.id = asked.id))",
    )
    .bind(organization)
    .bind(new.account)
    .bind(&categories)
    .bind(new.kind)
    .bind(&events)
    .fetch_one(tx)
    .await?;
    for (known, field) in [
        (account, "account"),
        (category, "category"),
        (event, "event"),
    ] {
        if !known {
            return Err(Error::invalid(field, "unknown"));
        }
    }
    Ok(())
}

/// The next number of the organization, which its lock keeps for this one:
/// if it comes to nothing, so does the number.
async fn next_number(tx: &mut PgConnection, organization: Uuid) -> Result<i32> {
    let number = sqlx::query_scalar(
        "update organizations set last_number = last_number + 1 where id = $1
         returning last_number",
    )
    .bind(organization)
    .fetch_one(tx)
    .await?;
    Ok(number)
}

struct Reversal {
    /// Nil for one of the database's making.
    id: Uuid,
    reason: Option<String>,
}

/// Undoes `wrong` by an entry on the same day, so that nothing is left of it
/// in any year or event.
async fn make_reversal(
    tx: &mut PgConnection,
    by: &Treasurer,
    wrong: Uuid,
    reversal: &Reversal,
) -> Result<Recorded> {
    let (kind, reversed): (String, bool) = sqlx::query_as(
        "select kind, exists (select from entries x where x.reverses = e.id)
         from entries e where organization_id = $1 and id = $2",
    )
    .bind(by.organization)
    .bind(wrong)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    if reversed || kind == "reversal" {
        return Err(Error::Conflict("already_reversed"));
    }
    let number = next_number(&mut *tx, by.organization).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into entries (id, organization_id, number, kind, day, description, party, reason,
                              reverses, created_by)
         select coalesce(nullif($3, '00000000-0000-0000-0000-000000000000'), gen_random_uuid()),
                organization_id, $4, 'reversal', day, description, party, $5, id, $6
         from entries where organization_id = $1 and id = $2
         returning id",
    )
    .bind(by.organization)
    .bind(wrong)
    .bind(reversal.id)
    .bind(number)
    .bind(&reversal.reason)
    .bind(by.id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "insert into postings (entry_id, organization_id, line, account_id, category_id, event_id,
                               amount)
         select $2, organization_id, line, account_id, category_id, event_id, -amount
         from postings where entry_id = $1",
    )
    .bind(wrong)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let detail = json!({ "entry": wrong, "by": id, "number": number });
    changes::add(tx, by.organization, by.id, Kind::EntryReversed, detail).await?;
    Ok(Recorded { id, number })
}

#[derive(Deserialize)]
struct NewReversal {
    /// As of a new entry.
    id: Uuid,
    reason: String,
}

async fn reverse(
    State(state): State<AppState>,
    by: Treasurer,
    Path(EntryPath { entry }): Path<EntryPath>,
    Json(new): Json<NewReversal>,
) -> Result<(StatusCode, Json<Recorded>)> {
    let reason = line("reason", &new.reason, 200)?;
    let mut tx = begin(&state, &by).await?;
    if let Some(old) = recorded(&mut tx, &by, new.id).await? {
        let same = old.reverses.as_ref().is_some_and(|of| of.id == entry)
            && old.reason.as_deref() == Some(&reason);
        return again(&old, same);
    }
    let reversal = Reversal {
        id: new.id,
        reason: Some(reason),
    };
    let recorded = make_reversal(&mut tx, &by, entry, &reversal).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(recorded)))
}

#[derive(Deserialize)]
struct MoreReceipts {
    receipts: Vec<Uuid>,
}

async fn add_receipts(
    State(state): State<AppState>,
    by: Treasurer,
    Path(EntryPath { entry }): Path<EntryPath>,
    Json(new): Json<MoreReceipts>,
) -> Result<StatusCode> {
    receipts::add(&state, &by, entry, &new.receipts).await?;
    Ok(StatusCode::NO_CONTENT)
}
