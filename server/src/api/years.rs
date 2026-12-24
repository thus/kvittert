//! Closing a year once its accounts are done, and opening it again. Nothing
//! is recorded on a day of a closed year, which the database sees to as well.

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, types::Json as Sql};
use time::Date;
use uuid::Uuid;

use super::{Json, Path, Right, books, line};
use crate::{
    AppState,
    auth::{Administrator, Treasurer},
    changes::{self, Kind},
    error::{Error, Result},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/organizations/{organization}/years/{year}/closing",
            get(remains).post(close),
        )
        .route(
            "/organizations/{organization}/years/{year}/opening",
            post(open),
        )
}

#[derive(Deserialize)]
pub(super) struct Year {
    /// That it begins in.
    pub(super) year: i32,
}

/// Refuses a change of what a closed year begins with, which is so for all
/// of them.
pub(super) async fn check_none_closed(tx: &mut PgConnection, organization: Uuid) -> Result<()> {
    let closed: bool =
        sqlx::query_scalar("select exists (select from closed_years where organization_id = $1)")
            .bind(organization)
            .fetch_one(tx)
            .await?;
    if closed {
        Err(Error::Conflict("year_closed"))
    } else {
        Ok(())
    }
}

/// Whether `day` is of a closed year.
pub(super) async fn is_closed(
    tx: &mut PgConnection,
    organization: Uuid,
    day: Date,
) -> Result<bool> {
    let closed = sqlx::query_scalar(
        "select exists (select from closed_years where organization_id = $1 and last_day >= $2)",
    )
    .bind(organization)
    .bind(day)
    .fetch_one(tx)
    .await?;
    Ok(closed)
}

/// Where a year is among the others.
#[derive(sqlx::FromRow)]
pub(super) struct Standing {
    first_day: Date,
    last_day: Date,
    today: Date,
    /// Whether it is the first of the accounts.
    first: bool,
    /// The last day of the last that is closed.
    closed_to: Option<Date>,
}

impl Standing {
    pub(super) fn closed(&self) -> bool {
        self.closed_to >= Some(self.last_day)
    }
}

pub(super) async fn standing(
    tx: &mut PgConnection,
    organization: Uuid,
    year: i32,
) -> Result<Standing> {
    if !(2000..=2100).contains(&year) {
        return Err(Error::NotFound);
    }
    sqlx::query_as(
        "select y.first_day, y.last_day, (now() at time zone 'Europe/Oslo')::date as today,
                y.first_day <= y.begins as first,
                (select max(last_day) from closed_years where organization_id = $1) as closed_to
         from (select begins,
                      make_date($2, extract(month from begins)::integer, 1) as first_day,
                      make_date($2 + 1, extract(month from begins)::integer, 1) - 1 as last_day
               from organizations where id = $1) y
         where y.last_day > y.begins",
    )
    .bind(organization)
    .bind(year)
    .fetch_optional(tx)
    .await?
    .ok_or(Error::NotFound)
}

/// What is left to do in a year, or worth knowing of, before it is closed.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Remains {
    #[serde(flatten)]
    counts: Counts,
    accounts: Vec<Checked>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Counts {
    /// Transactions of the bank that are neither recorded nor set aside, which
    /// stop the closing.
    unrecorded: i64,
    /// Outlays that were not paid by the end of the year.
    unpaid: i64,
    /// What was bought with an explanation in place of a receipt.
    without_receipt: i64,
}

/// An account at the end of a year, or as of the bank's latest balance if that
/// is from before.
#[derive(Serialize, sqlx::FromRow)]
struct Checked {
    id: Uuid,
    /// What the accounts say there was at the end of the year.
    balance: i64,
    /// The day it is compared with the bank on. None without a balance.
    day: Option<Date>,
    /// What the bank had more than the accounts then, and what is known to set
    /// them apart, which stops the closing if it is anything.
    apart: Option<i64>,
    /// Entries until then that no transaction is linked to.
    unseen: Sql<Vec<Unseen>>,
    /// How many there are after that day, which the bank has not told of.
    later: i64,
    /// Whether any transactions until then are set aside.
    aside: bool,
}

#[derive(Serialize, Deserialize)]
struct Unseen {
    id: Uuid,
    number: i32,
    amount: i64,
}

impl Remains {
    async fn of(tx: &mut PgConnection, organization: Uuid, standing: &Standing) -> Result<Self> {
        let counts = sqlx::query_as(
            "select (select count(*) from bank_lines
                     where organization_id = $1 and day <= $3 and entry_id is null
                         and not skipped) as unrecorded,
                    (select count(*) from entries e
                     where e.organization_id = $1 and e.kind = 'outlay' and e.day <= $3
                         and not exists (select from entries x where x.reverses = e.id)
                         and not exists (select from settlements s
                                              join entries p on p.id = s.payment_id
                                         where s.outlay_id = e.id and p.day <= $3)) as unpaid,
                    (select count(*) from entries e
                     where e.organization_id = $1 and e.kind in ('expense', 'outlay')
                         and e.day between $2 and $3
                         and not exists (select from entries x where x.reverses = e.id)
                         and not exists (select from entry_receipts r
                                         where r.entry_id = e.id)) as without_receipt",
        )
        .bind(organization)
        .bind(standing.first_day)
        .bind(standing.last_day)
        .fetch_one(&mut *tx)
        .await?;
        // Each balance of the bank, less what came after the year, is what it
        // had then. What it has on another side of that day than the accounts
        // do, and what is not recorded, is known. One that matches is enough:
        // later files may leave something out. What is set aside is either not
        // in the accounts, or is there otherwise, such as one told of twice:
        // it matches if it does either way. Without any from the end of the year or later, the
        // latest tells how it was as of its own day.
        let accounts = sqlx::query_as(
            "select a.id, a.opening + coalesce((
                        select sum(p.amount) from postings p join entries e on e.id = p.entry_id
                        where p.account_id = a.id and e.day <= $2), 0)::bigint as balance,
                    c.day, c.apart, u.unseen, u.later,
                    exists (select from bank_lines t
                            where t.account_id = a.id and t.skipped and t.day <= c.day) as aside
             from accounts a
                  left join lateral (
                      select o.day, r.apart
                      from bank_imports i
                           cross join lateral (select least(i.balance_day, $2) as day) o
                           cross join lateral (
                               select coalesce(sum(p.amount), 0) as booked
                               from postings p join entries e on e.id = p.entry_id
                               where p.account_id = a.id and e.day <= o.day) b
                           cross join lateral (
                               select coalesce(sum(t.amount) filter (
                                          where t.day > o.day and t.day <= i.balance_day
                                      ), 0) as after,
                                      coalesce(sum(t.amount) filter (
                                          where t.day <= o.day and (e.id is null or e.day > o.day)
                                      ), 0) as known,
                                      coalesce(sum(t.amount) filter (
                                          where t.day > o.day and e.day <= o.day), 0) as ahead,
                                      coalesce(sum(t.amount) filter (
                                          where t.skipped and t.day <= i.balance_day), 0) as aside
                               from bank_lines t left join entries e on e.id = t.entry_id
                               where t.account_id = a.id) l
                           cross join lateral (
                               select (i.balance - l.after - a.opening - b.booked - l.known
                                       + l.ahead)::bigint as apart) s
                           cross join lateral (
                               select case when s.apart + l.aside = 0 then 0 else s.apart end
                                          as apart) r
                      where i.account_id = a.id
                          and not exists (select from bank_imports n
                                          where n.account_id = a.id
                                              and n.balance_day = i.balance_day
                                              and n.imported_at > i.imported_at)
                          and i.balance_day >= least($2, (select max(balance_day) from bank_imports
                                                          where account_id = a.id))
                      order by r.apart <> 0, i.balance_day desc
                      limit 1) c on true
                  cross join lateral (
                      select coalesce(jsonb_agg(jsonb_build_object(
                                 'id', e.id, 'number', e.number, 'amount', p.amount)
                                 order by e.number) filter (where e.day <= c.day), '[]') as unseen,
                             count(*) filter (where e.day > c.day) as later
                      from entries e join postings p on p.entry_id = e.id
                      where p.account_id = a.id and e.day <= $2 and e.kind <> 'reversal'
                          and not exists (select from entries x where x.reverses = e.id)
                          and not exists (select from bank_lines t
                                          where t.entry_id = e.id and t.account_id = a.id)) u
             where a.organization_id = $1 and a.kind <> 'owed'
             order by a.number",
        )
        .bind(organization)
        .bind(standing.last_day)
        .fetch_all(tx)
        .await?;
        Ok(Self { counts, accounts })
    }
}

async fn remains(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Year { year }): Path<Year>,
) -> Result<Json<Remains>> {
    // In one transaction, for all of it to be of the same moment.
    let mut tx = books::begin(&state, &by).await?;
    let standing = standing(&mut tx, by.organization, year).await?;
    let remains = Remains::of(&mut tx, by.organization, &standing).await?;
    Ok(Json(remains))
}

async fn close(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Year { year }): Path<Year>,
) -> Result<StatusCode> {
    let mut tx = books::begin(&state, &by).await?;
    let standing = standing(&mut tx, by.organization, year).await?;
    if standing.closed() {
        // Asked for twice.
        return Ok(StatusCode::NO_CONTENT);
    }
    if standing.last_day >= standing.today {
        return Err(Error::Conflict("year_not_over"));
    }
    if !standing.first && standing.closed_to != standing.first_day.previous_day() {
        return Err(Error::Conflict("year_before_open"));
    }
    let remains = Remains::of(&mut tx, by.organization, &standing).await?;
    if remains.counts.unrecorded > 0 {
        return Err(Error::Conflict("year_unrecorded"));
    }
    if remains
        .accounts
        .iter()
        .any(|account| account.apart.is_some_and(|apart| apart != 0))
    {
        return Err(Error::Conflict("year_apart"));
    }
    sqlx::query(
        "insert into closed_years (organization_id, first_day, last_day, closed_by)
         values ($1, $2, $3, $4)",
    )
    .bind(by.organization)
    .bind(standing.first_day)
    .bind(standing.last_day)
    .bind(by.id)
    .execute(&mut *tx)
    .await?;
    let detail = json!({ "year": year });
    changes::add(&mut tx, by.organization, by.id, Kind::YearClosed, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Why {
    reason: String,
}

/// Opens the last that is closed, as those after it begin with what it ends
/// with.
async fn open(
    State(state): State<AppState>,
    by: Administrator,
    Path(Year { year }): Path<Year>,
    Json(why): Json<Why>,
) -> Result<StatusCode> {
    let reason = line("reason", &why.reason, 200)?;
    let mut tx = super::begin(&state, by.organization, by.id, Right::Administrator).await?;
    let standing = standing(&mut tx, by.organization, year).await?;
    if !standing.closed() {
        // Asked for twice.
        return Ok(StatusCode::NO_CONTENT);
    }
    if standing.closed_to > Some(standing.last_day) {
        return Err(Error::Conflict("year_after_closed"));
    }
    sqlx::query("delete from closed_years where organization_id = $1 and last_day = $2")
        .bind(by.organization)
        .bind(standing.last_day)
        .execute(&mut *tx)
        .await?;
    let detail = json!({ "year": year, "reason": reason });
    changes::add(&mut tx, by.organization, by.id, Kind::YearOpened, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
