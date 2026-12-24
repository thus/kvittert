//! What has come in and gone out. Of an entry only the wording changes: else
//! it is reversed, and what corrects it is recorded as another. Payments are made in
//! payments.rs.

use std::iter;

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, PgConnection, types::Json as Sql};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{
    Json, Path, Query, bank,
    books::{MOST, begin},
    line, optional_line,
    receipts::{self, Receipt},
    years,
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
        .route(
            "/organizations/{organization}/entries/{entry}/wording",
            put(reword),
        )
}

const MAX_LINES: usize = 50;

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub(super) struct Entry {
    pub(super) id: Uuid,
    pub(super) number: i32,
    /// `income`, `expense`, `outlay`, `payment`, `transfer` or `reversal`.
    pub(super) kind: String,
    pub(super) day: Date,
    description: String,
    /// Who was paid, or who paid.
    party: Option<String>,
    no_receipt: Option<String>,
    reason: Option<String>,
    /// Where the money was or came; nowhere for an outlay.
    pub(super) account: Option<Uuid>,
    /// Where it was moved.
    to: Option<Uuid>,
    /// Where an outlay is to be paid back from.
    pay_from: Option<Uuid>,
    /// What came to `to`, or else what it does to the account or to what is
    /// owed: less than nothing for what is paid.
    total: i64,
    /// What it is of, and does to the result.
    lines: Sql<Vec<Line>>,
    /// Those lines and the rest: debit is more than nothing, and credit less.
    postings: Sql<Vec<Posting>>,
    receipts: Sql<Vec<Receipt>>,
    /// Other entries this one is about, and those about it.
    reverses: Option<Sql<Reference>>,
    reversed_by: Option<Sql<Reference>>,
    corrects: Option<Sql<Reference>>,
    corrected_by: Option<Sql<Reference>>,
    /// The outlays a payment is of, and the payment an outlay is paid by.
    pub(super) settles: Sql<Vec<Reference>>,
    paid_by: Option<Sql<Paid>>,
    /// The transactions of the bank that it records.
    bank_lines: Sql<Vec<Uuid>>,
    /// What it said before, the latest first.
    rewordings: Sql<Vec<Rewording>>,
    recorded_by: String,
    #[serde(with = "time::serde::rfc3339")]
    recorded_at: OffsetDateTime,
}

/// A part of the total.
#[derive(Deserialize, Serialize)]
struct Line {
    category: Uuid,
    activity: Option<Uuid>,
    amount: i64,
}

#[derive(Deserialize, Serialize)]
struct Posting {
    account: Option<Uuid>,
    category: Option<Uuid>,
    activity: Option<Uuid>,
    amount: i64,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Reference {
    pub(super) id: Uuid,
    number: i32,
}

#[derive(Deserialize, Serialize)]
struct Paid {
    id: Uuid,
    number: i32,
    day: Date,
    account: Uuid,
}

/// What an entry said until someone changed that.
#[derive(Deserialize, Serialize)]
struct Rewording {
    by: String,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    was: Wording,
}

/// What is said of an entry, which the accounts are not made of.
#[derive(PartialEq, Eq, Deserialize, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Wording {
    description: String,
    party: Option<String>,
    no_receipt: Option<String>,
}

/// Entries as they are told, of `organization_id = $1` and what `and` adds.
pub(super) fn select(and: &str) -> AssertSqlSafe<String> {
    let reference = |of: &str| {
        format!(
            "(select jsonb_build_object('id', x.id, 'number', x.number) from entries x where {of})"
        )
    };
    AssertSqlSafe(format!(
        "select e.id, e.number, e.kind, e.day, e.description, e.party, e.no_receipt, e.reason,
                case when f.kind <> 'owed' then a.account_id end as account,
                m.account_id as to, e.pay_from, coalesce(m.amount, a.amount) as total,
                (select coalesce(jsonb_agg(jsonb_build_object('category', p.category_id,
                                                              'activity', p.activity_id,
                                                              'amount', -p.amount)
                                           order by p.line), '[]')
                 from postings p
                 where p.entry_id = e.id and p.category_id is not null) as lines,
                (select jsonb_agg(jsonb_build_object('account', p.account_id,
                                                     'category', p.category_id,
                                                     'activity', p.activity_id,
                                                     'amount', p.amount) order by p.line)
                 from postings p where p.entry_id = e.id) as postings,
                (select coalesce(jsonb_agg(jsonb_build_object('id', r.id, 'name', r.name,
                                                              'mediaType', r.media_type,
                                                              'size', r.size)
                                           order by er.position), '[]')
                 from entry_receipts er join receipts r on r.id = er.receipt_id
                 where er.entry_id = e.id) as receipts,
                {} as reverses, {} as reversed_by, {} as corrects, {} as corrected_by,
                (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'number', x.number)
                                           order by x.number), '[]')
                 from settlements s join entries x on x.id = s.outlay_id
                 where s.payment_id = e.id) as settles,
                (select jsonb_build_object('id', x.id, 'number', x.number, 'day', x.day,
                                           'account', y.account_id)
                 from settlements s
                      join entries x on x.id = s.payment_id
                      join postings y on y.entry_id = x.id and y.line = 0
                 where s.outlay_id = e.id) as paid_by,
                (select coalesce(jsonb_agg(b.id order by b.id), '[]')
                 from bank_lines b where b.entry_id = e.id) as bank_lines,
                (select coalesce(jsonb_agg(jsonb_build_object('by', w.name, 'at', c.at,
                                                              'was', c.detail -> 'was')
                                           order by c.id desc), '[]')
                 from changes c join users w on w.id = c.user_id
                 where c.kind = 'entry_reworded' and c.detail ->> 'entry' = e.id::text)
                    as rewordings,
                u.name as recorded_by, e.created_at as recorded_at
         from entries e
              -- The first is always of an account, and the next is if money was moved.
              join postings a on a.entry_id = e.id and a.line = 0
              join accounts f on f.id = a.account_id
              left join (postings m join accounts g on g.id = m.account_id and g.kind <> 'owed')
                  on m.entry_id = e.id and m.line = 1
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

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
enum NewKind {
    Income,
    Expense,
    Outlay,
    Transfer,
}

impl NewKind {
    fn name(self) -> &'static str {
        match self {
            Self::Income => "income",
            Self::Expense => "expense",
            Self::Outlay => "outlay",
            Self::Transfer => "transfer",
        }
    }

    /// Of the categories it can have.
    fn category(self) -> &'static str {
        match self {
            Self::Income => "income",
            _ => "expense",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewEntry {
    /// Made by who asks, so that asking twice records it once.
    id: Uuid,
    kind: NewKind,
    day: Date,
    description: String,
    party: Option<String>,
    no_receipt: Option<String>,
    /// Where the money comes, or goes from; for an outlay, once it is paid.
    account: Uuid,
    /// Of a transfer: where it goes, and how much arrives.
    to: Option<Uuid>,
    amount: Option<i64>,
    /// Each of more than nothing, whichever way the money goes. Those of a
    /// transfer are fees, which it need not have.
    lines: Vec<Line>,
    receipts: Vec<Uuid>,
    /// The one that is reversed, as this is what it should have been.
    corrects: Option<Uuid>,
    /// The transaction of the bank that it records.
    bank_line: Option<Uuid>,
    /// Refuses a transfer that may be there from the other account, for one
    /// that is only confirmed.
    #[serde(default)]
    unless_there: bool,
}

#[derive(Serialize)]
pub(super) struct Recorded {
    pub(super) id: Uuid,
    pub(super) number: i32,
}

async fn record(
    State(state): State<AppState>,
    by: Treasurer,
    Json(mut new): Json<NewEntry>,
) -> Result<(StatusCode, Json<Recorded>)> {
    // As they are recorded.
    new.description = line("description", &new.description, 200)?;
    new.party = if new.kind == NewKind::Outlay {
        let party = new.party.as_deref().unwrap_or_default();
        Some(line("party", party, 100)?)
    } else {
        optional_line("party", new.party.as_deref(), 100)?
    };
    let bought = matches!(new.kind, NewKind::Expense | NewKind::Outlay);
    new.no_receipt = if new.receipts.is_empty() && bought {
        let why = new.no_receipt.as_deref().unwrap_or_default();
        Some(line("noReceipt", why, 200)?)
    } else {
        None
    };
    let total = check_lines(&new)?;

    let mut tx = begin(&state, &by).await?;
    if let Some(entry) = recorded(&mut tx, &by, new.id).await? {
        let same = is_same(&mut tx, &entry, &new).await?;
        return again(&entry, same);
    }
    check_day(&mut tx, by.organization, new.day).await?;
    check_known(&mut tx, by.organization, &new).await?;
    if new.unless_there
        && let (Some(line), Some(to)) = (new.bank_line, new.to)
    {
        bank::check_not_moved(&mut tx, by.organization, line, [new.account, to]).await?;
    }
    let undone = match new.corrects {
        Some(wrong) => Some(undo_wrong(&mut tx, &by, &new, wrong, total).await?),
        None => None,
    };
    let number = next_number(&mut tx, by.organization).await?;
    sqlx::query(
        "insert into entries (id, organization_id, number, kind, day, description, party,
                              no_receipt, corrects, created_by, pay_from)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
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
    .bind((new.kind == NewKind::Outlay).then_some(new.account))
    .execute(&mut *tx)
    .await?;
    let postings = postings_of(&mut tx, by.organization, &new, total).await?;
    add_postings(&mut tx, by.organization, new.id, &postings).await?;
    receipts::attach(&mut tx, by.organization, new.id, &new.receipts).await?;
    if let Some(undone) = undone {
        if let Some(payment) = undone.payment {
            settle(&mut tx, by.organization, payment, new.id).await?;
        }
        for line in undone.bank_lines {
            bank::link_if_same(&mut tx, by.organization, line, new.id).await?;
        }
    }
    if let Some(line) = new.bank_line {
        bank::link(&mut tx, &by, line, new.id).await?;
    }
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

/// What the lines of `new` add up to, with what is moved.
fn check_lines(new: &NewEntry) -> Result<i64> {
    let moved = match (new.kind, new.to, new.amount) {
        (NewKind::Transfer, Some(to), Some(amount)) => {
            if to == new.account {
                return Err(Error::invalid("to", "same_account"));
            }
            Some(amount)
        }
        (NewKind::Transfer, _, _) => return Err(Error::invalid("to", "required")),
        (_, None, None) => None,
        _ => return Err(Error::invalid("to", "not_a_transfer")),
    };
    if new.lines.len() > MAX_LINES || (new.lines.is_empty() && moved.is_none()) {
        return Err(Error::invalid("lines", "too_many"));
    }
    let mut total = 0;
    for amount in new.lines.iter().map(|line| line.amount).chain(moved) {
        // Each is little enough for all of them not to be too much to add.
        if !(1..=MOST).contains(&amount) {
            return Err(Error::invalid("lines", "not_an_amount"));
        }
        total += amount;
    }
    if total > MOST {
        return Err(Error::invalid("lines", "not_an_amount"));
    }
    Ok(total)
}

/// What `new` posts, that of the account first.
async fn postings_of(
    tx: &mut PgConnection,
    organization: Uuid,
    new: &NewEntry,
    total: i64,
) -> Result<Vec<Posting>> {
    let out = if new.kind == NewKind::Income { -1 } else { 1 };
    let account = if new.kind == NewKind::Outlay {
        owed(tx, organization).await?
    } else {
        new.account
    };
    let of_account = |account, amount| Posting {
        account: Some(account),
        category: None,
        activity: None,
        amount,
    };
    let mut postings = vec![of_account(account, -out * total)];
    if let (Some(to), Some(amount)) = (new.to, new.amount) {
        postings.push(of_account(to, amount));
    }
    postings.extend(new.lines.iter().map(|line| Posting {
        account: None,
        category: Some(line.category),
        activity: line.activity,
        amount: out * line.amount,
    }));
    Ok(postings)
}

/// The account of what is owed for outlays.
async fn owed(tx: &mut PgConnection, organization: Uuid) -> Result<Uuid> {
    let id =
        sqlx::query_scalar("select id from accounts where organization_id = $1 and kind = 'owed'")
            .bind(organization)
            .fetch_one(tx)
            .await?;
    Ok(id)
}

async fn add_postings(
    tx: &mut PgConnection,
    organization: Uuid,
    entry: Uuid,
    postings: &[Posting],
) -> Result<()> {
    for (line, posting) in (0_i16..).zip(postings) {
        sqlx::query(
            "insert into postings (entry_id, organization_id, line, account_id, category_id,
                                   activity_id, amount)
             values ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(entry)
        .bind(organization)
        .bind(line)
        .bind(posting.account)
        .bind(posting.category)
        .bind(posting.activity)
        .bind(posting.amount)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

pub(super) async fn settle(
    tx: &mut PgConnection,
    organization: Uuid,
    payment: Uuid,
    outlay: Uuid,
) -> Result<()> {
    sqlx::query(
        "insert into settlements (organization_id, payment_id, outlay_id) values ($1, $2, $3)",
    )
    .bind(organization)
    .bind(payment)
    .bind(outlay)
    .execute(tx)
    .await?;
    Ok(())
}

/// What was of an entry that is corrected, and may be of the new one.
struct Undone {
    payment: Option<Uuid>,
    bank_lines: Vec<Uuid>,
}

/// Reverses `wrong`, as `new` is what it should have been. If it is an outlay
/// that is paid, the payment is right only for an outlay of as much.
async fn undo_wrong(
    tx: &mut PgConnection,
    by: &Treasurer,
    new: &NewEntry,
    wrong: Uuid,
    total: i64,
) -> Result<Undone> {
    let (kind, amount): (String, i64) = sqlx::query_as(
        "select e.kind, p.amount from entries e join postings p on p.entry_id = e.id and p.line = 0
         where e.organization_id = $1 and e.id = $2",
    )
    .bind(by.organization)
    .bind(wrong)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    if kind == "payment" {
        return Err(Error::Conflict("is_payment"));
    }
    let paid: Option<(Uuid, Date)> = sqlx::query_as(
        "delete from settlements s using entries e
         where s.outlay_id = $1 and e.id = s.payment_id returning e.id, e.day",
    )
    .bind(wrong)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((_, day)) = paid {
        if new.kind != NewKind::Outlay || -amount != total {
            return Err(Error::Conflict("is_paid"));
        }
        if new.day > day {
            return Err(Error::invalid("day", "paid_before"));
        }
    }
    let bank_lines = bank::unlink(&mut *tx, wrong).await?;
    let reversal = Reversal {
        id: Uuid::nil(),
        reason: None,
    };
    make_reversal(tx, by, wrong, &reversal).await?;
    Ok(Undone {
        payment: paid.map(|(payment, _)| payment),
        bank_lines,
    })
}

/// The entry of `id`, if it is recorded already: of the organization alone.
pub(super) async fn recorded(
    tx: &mut PgConnection,
    by: &Treasurer,
    id: Uuid,
) -> Result<Option<Entry>> {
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
pub(super) fn again(entry: &Entry, same: bool) -> Result<(StatusCode, Json<Recorded>)> {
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
    let lines = entry.lines.iter().zip(&new.lines).all(|(old, new)| {
        old.category == new.category
            && old.activity == new.activity
            && old.amount.abs() == new.amount.abs()
    });
    let account = if new.kind == NewKind::Outlay {
        entry.pay_from
    } else {
        entry.account
    };
    Ok(entry.kind == new.kind.name()
        && entry.day == new.day
        && entry.description == new.description
        && entry.party == new.party
        && entry.no_receipt == new.no_receipt
        && account == Some(new.account)
        && entry.to == new.to
        && new.amount.is_none_or(|amount| amount == entry.total)
        && entry.corrects.as_ref().map(|corrected| corrected.id) == new.corrects
        && entry.lines.len() == new.lines.len()
        && lines
        && receipts.is_some_and(|receipts| receipts.0 == new.receipts))
}

pub(super) async fn check_day(tx: &mut PgConnection, organization: Uuid, day: Date) -> Result<()> {
    let (early, late): (bool, bool) = sqlx::query_as(
        "select $2 < begins, $2 > (now() at time zone 'Europe/Oslo')::date
         from organizations where id = $1",
    )
    .bind(organization)
    .bind(day)
    .fetch_one(&mut *tx)
    .await?;
    if early {
        Err(Error::invalid("day", "before_start"))
    } else if late {
        Err(Error::invalid("day", "in_future"))
    } else if years::is_closed(tx, organization, day).await? {
        Err(Error::invalid("day", "year_closed"))
    } else {
        Ok(())
    }
}

/// Whether what `new` is recorded with is of the organization, and its
/// categories of the way the money goes.
async fn check_known(tx: &mut PgConnection, organization: Uuid, new: &NewEntry) -> Result<()> {
    let categories: Vec<Uuid> = new.lines.iter().map(|line| line.category).collect();
    let accounts: Vec<Uuid> = iter::once(new.account).chain(new.to).collect();
    let activities: Vec<Uuid> = new.lines.iter().filter_map(|line| line.activity).collect();
    let (account, category, activity): (bool, bool, bool) = sqlx::query_as(
        "select not exists (select from unnest($2::uuid[]) as asked (id)
                            where not exists (select from accounts a
                                              where a.organization_id = $1 and a.id = asked.id
                                                  and a.kind <> 'owed')),
                not exists (select from unnest($3::uuid[]) as asked (id)
                            where not exists (select from categories c
                                              where c.organization_id = $1 and c.id = asked.id
                                                  and c.kind = $4)),
                not exists (select from unnest($5::uuid[]) as asked (id)
                            where not exists (select from activities e
                                              where e.organization_id = $1 and e.id = asked.id))",
    )
    .bind(organization)
    .bind(&accounts)
    .bind(&categories)
    .bind(new.kind.category())
    .bind(&activities)
    .fetch_one(tx)
    .await?;
    for (known, field) in [
        (account, "account"),
        (category, "category"),
        (activity, "activity"),
    ] {
        if !known {
            return Err(Error::invalid(field, "unknown"));
        }
    }
    Ok(())
}

/// The next number of the organization, which its lock keeps for this one:
/// if it comes to nothing, so does the number.
pub(super) async fn next_number(tx: &mut PgConnection, organization: Uuid) -> Result<i32> {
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
/// in any year or activity.
async fn make_reversal(
    tx: &mut PgConnection,
    by: &Treasurer,
    wrong: Uuid,
    reversal: &Reversal,
) -> Result<Recorded> {
    let (kind, day, reversed, paid): (String, Date, bool, bool) = sqlx::query_as(
        "select kind, day, exists (select from entries x where x.reverses = e.id),
                exists (select from settlements s where s.outlay_id = e.id)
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
    if paid {
        return Err(Error::Conflict("is_paid"));
    }
    if years::is_closed(&mut *tx, by.organization, day).await? {
        return Err(Error::Conflict("year_closed"));
    }
    // What a payment was of is to be paid again.
    sqlx::query("delete from settlements where payment_id = $1")
        .bind(wrong)
        .execute(&mut *tx)
        .await?;
    bank::unlink(&mut *tx, wrong).await?;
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
        "insert into postings (entry_id, organization_id, line, account_id, category_id, activity_id,
                               amount)
         select $2, organization_id, line, account_id, category_id, activity_id, -amount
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

#[derive(Deserialize)]
struct NewWording {
    #[serde(flatten)]
    wording: Wording,
    /// What it is to replace, so that nothing is that one has not seen.
    was: Wording,
}

/// Changes what is said of an entry, which leaves the accounts as they are.
async fn reword(
    State(state): State<AppState>,
    by: Treasurer,
    Path(EntryPath { entry }): Path<EntryPath>,
    Json(NewWording {
        wording: new,
        was: seen,
    }): Json<NewWording>,
) -> Result<StatusCode> {
    let mut tx = begin(&state, &by).await?;
    let was: Wording = sqlx::query_as(
        "select description, party, no_receipt from entries where organization_id = $1 and id = $2",
    )
    .bind(by.organization)
    .bind(entry)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    let (kind, day, reversed): (String, Date, bool) = sqlx::query_as(
        "select kind, day, exists (select from entries x where x.reverses = e.id)
         from entries e where id = $1",
    )
    .bind(entry)
    .fetch_one(&mut *tx)
    .await?;
    if reversed || kind == "reversal" {
        return Err(Error::Conflict("already_reversed"));
    }
    if years::is_closed(&mut tx, by.organization, day).await? {
        return Err(Error::Conflict("year_closed"));
    }
    let new = Wording {
        // That of a payment of many outlays may be longer than others.
        description: line(
            "description",
            &new.description,
            was.description.chars().count().max(200),
        )?,
        party: if kind == NewKind::Outlay.name() {
            let party = new.party.as_deref().unwrap_or_default();
            Some(line("party", party, 100)?)
        } else {
            optional_line("party", new.party.as_deref(), 100)?
        },
        // Whether there was a receipt is not a matter of wording.
        no_receipt: if was.no_receipt.is_some() {
            let why = new.no_receipt.as_deref().unwrap_or_default();
            Some(line("noReceipt", why, 200)?)
        } else {
            None
        },
    };
    if new == was {
        return Ok(StatusCode::NO_CONTENT);
    }
    if seen != was {
        return Err(Error::Conflict("wording_changed"));
    }
    sqlx::query("update entries set description = $2, party = $3, no_receipt = $4 where id = $1")
        .bind(entry)
        .bind(&new.description)
        .bind(&new.party)
        .bind(&new.no_receipt)
        .execute(&mut *tx)
        .await?;
    let detail = json!({ "entry": entry, "was": was, "is": new });
    changes::add(&mut tx, by.organization, by.id, Kind::EntryReworded, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
