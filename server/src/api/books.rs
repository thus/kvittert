//! What entries are recorded with: accounts, categories and activities, and
//! what the accounts begin with. None that is used is deleted, so that what
//! refers to it stays whole, but closed.

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, Postgres, Transaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{Json, Path, Right, line, years};
use crate::{
    AppState,
    auth::{Member, Treasurer},
    changes::{self, Kind},
    error::{Error, Result},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/organizations/{organization}/books", get(books))
        .route("/organizations/{organization}/settings", put(set))
        .route("/organizations/{organization}/accounts", post(make_account))
        .route(
            "/organizations/{organization}/accounts/{id}",
            put(change_account).delete(delete_account),
        )
        .route(
            "/organizations/{organization}/categories",
            post(make_category),
        )
        .route(
            "/organizations/{organization}/categories/{id}",
            put(change_category).delete(delete_category),
        )
        .route(
            "/organizations/{organization}/activities",
            post(make_activity),
        )
        .route(
            "/organizations/{organization}/activities/{id}",
            put(change_activity).delete(delete_activity),
        )
}

/// The most øre there can be in one place: a hundred million kroner.
pub(super) const MOST: i64 = 10_000_000_000;
const MAX_NAME: usize = 80;

pub(super) async fn begin(
    state: &AppState,
    by: &Treasurer,
) -> Result<Transaction<'static, Postgres>> {
    super::begin(state, by.organization, by.id, Right::Treasurer).await
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
enum AccountKind {
    Bank,
    Savings,
    Vipps,
    Cash,
    /// What is owed to those who have paid for something, of which there is one.
    Owed,
}

/// Which way money goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub(super) enum Direction {
    Income,
    Expense,
}

#[derive(Serialize)]
struct Books {
    #[serde(flatten)]
    settings: Settings,
    closings: Vec<Closing>,
    /// The years that there is a budget for, by the year they begin in.
    budgets: Vec<i32>,
    accounts: Vec<Account>,
    categories: Vec<Category>,
    activities: Vec<Activity>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Settings {
    prefix: String,
    /// The first day of the accounts, and of a year.
    begins: Date,
    /// The first day of the first year that is not closed.
    open: Date,
    /// Whether anything is recorded, so that neither can change.
    used: bool,
    /// Whether neither `prefix` nor `begins` can change.
    settled: bool,
    today: Date,
    /// How many outlays are to be paid.
    unpaid: i64,
    /// How many transactions of the bank are neither recorded nor set aside.
    unrecorded: i64,
}

/// Of a year whose accounts are done.
#[derive(Serialize, sqlx::FromRow)]
struct Closing {
    /// That it begins in.
    year: i32,
    by: String,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Account {
    id: Uuid,
    number: i16,
    kind: AccountKind,
    name: String,
    /// That of the bank, of 11 digits.
    bank_number: Option<String>,
    opening: i64,
    closed: bool,
    /// Whether anything is of it, or it is what is owed, so that it cannot be
    /// deleted.
    used: bool,
    balance: i64,
}

#[derive(Serialize, sqlx::FromRow)]
struct Category {
    id: Uuid,
    number: i16,
    kind: Direction,
    name: String,
    closed: bool,
    /// Whether anything is recorded with it, so that it cannot be deleted.
    used: bool,
}

#[derive(Serialize, sqlx::FromRow)]
struct Activity {
    id: Uuid,
    name: String,
    /// If it is of one.
    day: Option<Date>,
    closed: bool,
    /// Whether anything is recorded with it, so that it cannot be deleted.
    used: bool,
}

/// Whether something is of the account `a`, the category `c` or the activity
/// `v`, in SQL. What was reversed counts too, as it is kept.
macro_rules! used {
    (accounts) => {
        "(a.kind = 'owed'
          or exists (select from postings p where p.account_id = a.id)
          or exists (select from entries e
                     where e.organization_id = a.organization_id and e.pay_from = a.id)
          or exists (select from bank_imports b
                     where b.organization_id = a.organization_id and b.account_id = a.id))"
    };
    (categories) => {
        "(exists (select from postings p where p.category_id = c.id)
          or exists (select from budget_lines b where b.category_id = c.id))"
    };
    (activities) => {
        "(exists (select from postings p where p.activity_id = v.id)
          or exists (select from budget_lines b where b.activity_id = v.id))"
    };
}

/// All of it but the entries, for everyone who has access.
async fn books(State(state): State<AppState>, by: Member) -> Result<Json<Books>> {
    let settings = sqlx::query_as(
        "select prefix, begins,
                coalesce((select max(last_day) + 1 from closed_years
                          where organization_id = $1), begins) as open,
                last_number > 0 as used,
                last_number > 0
                    or exists (select from bank_lines where organization_id = $1)
                    or exists (select from closed_years where organization_id = $1)
                    or exists (select from budget_lines where organization_id = $1) as settled,
                (now() at time zone 'Europe/Oslo')::date as today,
                (select count(*) from entries e
                 where e.organization_id = $1 and e.kind = 'outlay'
                     and not exists (select from entries x where x.reverses = e.id)
                     and not exists (select from settlements s where s.outlay_id = e.id)) as unpaid,
                (select count(*) from bank_lines
                 where organization_id = $1 and entry_id is null and not skipped) as unrecorded
         from organizations where id = $1",
    )
    .bind(by.organization)
    .fetch_one(&state.db)
    .await?;
    let closings = sqlx::query_as(
        "select extract(year from c.first_day)::integer as year, u.name as by, c.closed_at as at
         from closed_years c join users u on u.id = c.closed_by
         where c.organization_id = $1
         order by c.last_day desc",
    )
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    let budgets = sqlx::query_scalar(
        "select distinct year from budget_lines where organization_id = $1 order by year",
    )
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    let accounts = sqlx::query_as(concat!(
        "select a.id, a.number, a.kind, a.name, a.bank_number, a.opening, a.closed, ",
        used!(accounts),
        " as used,
                  (a.opening + coalesce(sum(p.amount), 0))::bigint as balance
           from accounts a left join postings p on p.account_id = a.id
           where a.organization_id = $1
           group by a.id
           order by a.number"
    ))
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    let categories = sqlx::query_as(concat!(
        "select id, number, kind, name, closed, ",
        used!(categories),
        " as used from categories c where organization_id = $1 order by number"
    ))
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    let activities = sqlx::query_as(concat!(
        "select id, name, day, closed, ",
        used!(activities),
        r#" as used from activities v where organization_id = $1
                order by day desc nulls first, name collate "nb-x-icu", id"#
    ))
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(Books {
        settings,
        closings,
        budgets,
        accounts,
        categories,
        activities,
    }))
}

#[derive(Deserialize)]
struct NewSettings {
    prefix: String,
    begins: Date,
}

/// Neither can change once something is recorded, whose ID is in the bank, or
/// there are transactions, which were taken from the first day on.
async fn set(
    State(state): State<AppState>,
    by: Treasurer,
    Json(new): Json<NewSettings>,
) -> Result<StatusCode> {
    let prefix = new.prefix.trim().to_uppercase();
    if !(1..=8).contains(&prefix.len()) || !prefix.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(Error::invalid("prefix", "not_a_prefix"));
    }
    if new.begins.day() != 1 || !(2000..=2100).contains(&new.begins.year()) {
        return Err(Error::invalid("begins", "not_first_day"));
    }
    let mut tx = begin(&state, &by).await?;
    let set = sqlx::query(
        "update organizations set prefix = $2, begins = $3
         where id = $1 and last_number = 0
             and not exists (select from bank_lines where organization_id = $1)
             and not exists (select from closed_years where organization_id = $1)
             and not exists (select from budget_lines where organization_id = $1)",
    )
    .bind(by.organization)
    .bind(&prefix)
    .bind(new.begins)
    .execute(&mut *tx)
    .await?;
    if set.rows_affected() == 0 {
        return Err(Error::Conflict("in_use"));
    }
    let detail = json!({ "prefix": prefix, "begins": new.begins });
    changes::add(
        &mut tx,
        by.organization,
        by.id,
        Kind::SettingsChanged,
        detail,
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
struct Made {
    id: Uuid,
}

#[derive(Deserialize)]
struct Item {
    id: Uuid,
}

/// Names and numbers are of one thing each.
fn taken(error: sqlx::Error) -> Error {
    match error.as_database_error() {
        Some(known) if known.is_unique_violation() => Error::Conflict(match known.constraint() {
            Some("accounts_number" | "categories_number") => "number_taken",
            Some("accounts_bank_number") => "bank_number_taken",
            _ => "name_taken",
        }),
        _ => error.into(),
    }
}

/// Whether `account` is one of the organization where money can be.
pub(super) async fn check_account(
    tx: &mut PgConnection,
    organization: Uuid,
    account: Uuid,
) -> Result<()> {
    let known: bool = sqlx::query_scalar(
        "select exists (select from accounts
                        where organization_id = $1 and id = $2 and kind <> 'owed')",
    )
    .bind(organization)
    .bind(account)
    .fetch_one(tx)
    .await?;
    if known {
        Ok(())
    } else {
        Err(Error::invalid("account", "unknown"))
    }
}

/// The digits of a number in a Norwegian bank, however it is spaced. The last
/// tells whether the others are right.
pub(super) fn bank_number(text: &str) -> Result<String> {
    let bare: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '.')
        .collect();
    let sum: u32 = bare
        .chars()
        .zip([5, 4, 3, 2, 7, 6, 5, 4, 3, 2, 1])
        .filter_map(|(digit, weight)| Some(digit.to_digit(10)? * weight))
        .sum();
    if bare.len() == 11 && bare.bytes().all(|b| b.is_ascii_digit()) && sum.is_multiple_of(11) {
        Ok(bare)
    } else {
        Err(Error::invalid("bankNumber", "not_a_bank_number"))
    }
}

fn check_range(number: i16, range: std::ops::RangeInclusive<i16>) -> Result<()> {
    if range.contains(&number) {
        Ok(())
    } else {
        Err(Error::invalid("number", "not_a_number"))
    }
}

impl Direction {
    fn numbers(self) -> std::ops::RangeInclusive<i16> {
        match self {
            Self::Income => 3000..=3999,
            Self::Expense => 4000..=8999,
        }
    }
}

/// Ends the change that made or changed `id`, if there was one.
async fn done(
    mut tx: Transaction<'static, Postgres>,
    by: &Treasurer,
    id: Option<Uuid>,
    kind: Kind,
    mut detail: serde_json::Value,
) -> Result<Json<Made>> {
    let id = id.ok_or(Error::NotFound)?;
    detail["id"] = json!(id);
    changes::add(&mut tx, by.organization, by.id, kind, detail).await?;
    tx.commit().await?;
    Ok(Json(Made { id }))
}

/// Deletes `id`, unless something is of it, with SQL that tells whether there
/// is, and that deletes it and tells what it was. Nothing is recorded in
/// between, as changes wait for each other.
async fn delete_unused(
    state: &AppState,
    by: &Treasurer,
    id: Uuid,
    (used, delete): (&'static str, &'static str),
    kind: Kind,
) -> Result<Json<Made>> {
    let tx = begin(state, by).await?;
    delete_unused_in(tx, by, id, (used, delete), kind).await
}

async fn delete_unused_in(
    mut tx: Transaction<'static, Postgres>,
    by: &Treasurer,
    id: Uuid,
    (used, delete): (&'static str, &'static str),
    kind: Kind,
) -> Result<Json<Made>> {
    let used: Option<bool> = sqlx::query_scalar(used)
        .bind(by.organization)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    if used.ok_or(Error::NotFound)? {
        return Err(Error::Conflict("item_used"));
    }
    let was: serde_json::Value = sqlx::query_scalar(delete)
        .bind(by.organization)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    done(tx, by, Some(id), kind, was).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewAccount {
    number: i16,
    kind: AccountKind,
    name: String,
    bank_number: Option<String>,
    opening: i64,
    #[serde(default)]
    closed: bool,
}

impl NewAccount {
    fn checked(mut self) -> Result<(Self, serde_json::Value)> {
        self.name = line("name", &self.name, MAX_NAME)?;
        if !(0..=MOST).contains(&self.opening) {
            return Err(Error::invalid("opening", "not_an_amount"));
        }
        if self.kind == AccountKind::Owed {
            check_range(self.number, 2000..=2999)?;
            // It begins with nothing, and is always in use.
            (self.opening, self.closed) = (0, false);
        } else {
            check_range(self.number, 1000..=1999)?;
        }
        self.bank_number = self
            .bank_number
            .filter(|_| matches!(self.kind, AccountKind::Bank | AccountKind::Savings))
            .filter(|text| !text.trim().is_empty())
            .map(|text| bank_number(&text))
            .transpose()?;
        let detail = json!({
            "number": self.number,
            "kind": self.kind,
            "name": self.name,
            "bankNumber": self.bank_number,
            "opening": self.opening,
            "closed": self.closed,
        });
        Ok((self, detail))
    }
}

async fn make_account(
    State(state): State<AppState>,
    by: Treasurer,
    Json(new): Json<NewAccount>,
) -> Result<(StatusCode, Json<Made>)> {
    let (new, detail) = new.checked()?;
    if new.kind == AccountKind::Owed {
        return Err(Error::invalid("kind", "not_a_kind"));
    }
    let mut tx = begin(&state, &by).await?;
    if new.opening != 0 {
        years::check_none_closed(&mut tx, by.organization).await?;
    }
    let id = sqlx::query_scalar(
        "insert into accounts (organization_id, kind, name, opening, closed, number, bank_number)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(by.organization)
    .bind(new.kind)
    .bind(&new.name)
    .bind(new.opening)
    .bind(new.closed)
    .bind(new.number)
    .bind(&new.bank_number)
    .fetch_optional(&mut *tx)
    .await
    .map_err(taken)?;
    let made = done(tx, &by, id, Kind::AccountMade, detail).await?;
    Ok((StatusCode::CREATED, made))
}

async fn opening_of(tx: &mut PgConnection, organization: Uuid, account: Uuid) -> Result<i64> {
    sqlx::query_scalar("select opening from accounts where organization_id = $1 and id = $2")
        .bind(organization)
        .bind(account)
        .fetch_optional(tx)
        .await?
        .ok_or(Error::NotFound)
}

async fn change_account(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Item { id }): Path<Item>,
    Json(new): Json<NewAccount>,
) -> Result<Json<Made>> {
    let (new, detail) = new.checked()?;
    let mut tx = begin(&state, &by).await?;
    let opening = opening_of(&mut tx, by.organization, id).await?;
    if opening != new.opening {
        years::check_none_closed(&mut tx, by.organization).await?;
    }
    // What is owed is never where money is, nor the other way around.
    let id = sqlx::query_scalar(
        "update accounts set kind = $3, name = $4, opening = $5, closed = $6, number = $7,
                             bank_number = $8
         where organization_id = $1 and id = $2 and (kind = 'owed') = ($3 = 'owed')
         returning id",
    )
    .bind(by.organization)
    .bind(id)
    .bind(new.kind)
    .bind(&new.name)
    .bind(new.opening)
    .bind(new.closed)
    .bind(new.number)
    .bind(&new.bank_number)
    .fetch_optional(&mut *tx)
    .await
    .map_err(taken)?;
    done(tx, &by, id, Kind::AccountChanged, detail).await
}

async fn delete_account(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Item { id }): Path<Item>,
) -> Result<Json<Made>> {
    let used = concat!(
        "select ",
        used!(accounts),
        " from accounts a where organization_id = $1 and id = $2"
    );
    let delete = "delete from accounts a where organization_id = $1 and id = $2
                  returning jsonb_build_object('number', number, 'kind', kind, 'name', name,
                      'bankNumber', bank_number, 'opening', opening, 'closed', closed)";
    let mut tx = begin(&state, &by).await?;
    if opening_of(&mut tx, by.organization, id).await? != 0 {
        years::check_none_closed(&mut tx, by.organization).await?;
    }
    delete_unused_in(tx, &by, id, (used, delete), Kind::AccountDeleted).await
}

#[derive(Deserialize)]
struct NewCategory {
    number: i16,
    kind: Direction,
    name: String,
}

async fn make_category(
    State(state): State<AppState>,
    by: Treasurer,
    Json(new): Json<NewCategory>,
) -> Result<(StatusCode, Json<Made>)> {
    let name = line("name", &new.name, MAX_NAME)?;
    check_range(new.number, new.kind.numbers())?;
    let mut tx = begin(&state, &by).await?;
    let id = sqlx::query_scalar(
        "insert into categories (organization_id, kind, name, number)
         values ($1, $2, $3, $4) returning id",
    )
    .bind(by.organization)
    .bind(new.kind)
    .bind(&name)
    .bind(new.number)
    .fetch_optional(&mut *tx)
    .await
    .map_err(taken)?;
    let detail = json!({ "number": new.number, "kind": new.kind, "name": name });
    let made = done(tx, &by, id, Kind::CategoryMade, detail).await?;
    Ok((StatusCode::CREATED, made))
}

/// Not of the other kind, which what is recorded with it is not.
#[derive(Deserialize)]
struct CategoryChange {
    number: i16,
    name: String,
    closed: bool,
}

async fn change_category(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Item { id }): Path<Item>,
    Json(new): Json<CategoryChange>,
) -> Result<Json<Made>> {
    let name = line("name", &new.name, MAX_NAME)?;
    let mut tx = begin(&state, &by).await?;
    let kind: Direction =
        sqlx::query_scalar("select kind from categories where organization_id = $1 and id = $2")
            .bind(by.organization)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::NotFound)?;
    check_range(new.number, kind.numbers())?;
    let id = sqlx::query_scalar(
        "update categories set name = $3, closed = $4, number = $5
         where organization_id = $1 and id = $2 returning id",
    )
    .bind(by.organization)
    .bind(id)
    .bind(&name)
    .bind(new.closed)
    .bind(new.number)
    .fetch_optional(&mut *tx)
    .await
    .map_err(taken)?;
    let detail = json!({ "number": new.number, "name": name, "closed": new.closed });
    done(tx, &by, id, Kind::CategoryChanged, detail).await
}

async fn delete_category(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Item { id }): Path<Item>,
) -> Result<Json<Made>> {
    let used = concat!(
        "select ",
        used!(categories),
        " from categories c where organization_id = $1 and id = $2"
    );
    let delete = "delete from categories c where organization_id = $1 and id = $2
                  returning jsonb_build_object('number', number, 'kind', kind, 'name', name,
                      'closed', closed)";
    delete_unused(&state, &by, id, (used, delete), Kind::CategoryDeleted).await
}

#[derive(Deserialize)]
struct NewActivity {
    name: String,
    day: Option<Date>,
    #[serde(default)]
    closed: bool,
}

impl NewActivity {
    fn checked(mut self) -> Result<(Self, serde_json::Value)> {
        self.name = line("name", &self.name, MAX_NAME)?;
        if self
            .day
            .is_some_and(|day| !(2000..=2100).contains(&day.year()))
        {
            return Err(Error::invalid("day", "not_a_day"));
        }
        let detail = json!({ "name": self.name, "day": self.day, "closed": self.closed });
        Ok((self, detail))
    }
}

/// Refuses `new` if there is another as it: most likely it is the same, which
/// was made though the answer never came. `id` is of the one that changes.
async fn check_other_activity(
    tx: &mut PgConnection,
    organization: Uuid,
    new: &NewActivity,
    id: Option<Uuid>,
) -> Result<()> {
    let same: bool = sqlx::query_scalar(
        "select exists (select from activities
                        where organization_id = $1 and lower(name) = lower($2)
                            and day is not distinct from $3
                            and id is distinct from $4)",
    )
    .bind(organization)
    .bind(&new.name)
    .bind(new.day)
    .bind(id)
    .fetch_one(tx)
    .await?;
    if same {
        Err(Error::Conflict("name_taken"))
    } else {
        Ok(())
    }
}

async fn make_activity(
    State(state): State<AppState>,
    by: Treasurer,
    Json(new): Json<NewActivity>,
) -> Result<(StatusCode, Json<Made>)> {
    let (new, detail) = new.checked()?;
    let mut tx = begin(&state, &by).await?;
    check_other_activity(&mut tx, by.organization, &new, None).await?;
    let id = sqlx::query_scalar(
        "insert into activities (organization_id, name, day, closed) values ($1, $2, $3, $4)
         returning id",
    )
    .bind(by.organization)
    .bind(&new.name)
    .bind(new.day)
    .bind(new.closed)
    .fetch_optional(&mut *tx)
    .await?;
    let made = done(tx, &by, id, Kind::ActivityMade, detail).await?;
    Ok((StatusCode::CREATED, made))
}

async fn change_activity(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Item { id }): Path<Item>,
    Json(new): Json<NewActivity>,
) -> Result<Json<Made>> {
    let (new, detail) = new.checked()?;
    let mut tx = begin(&state, &by).await?;
    let id: Option<Uuid> = sqlx::query_scalar(
        "update activities set name = $3, day = $4, closed = $5
         where organization_id = $1 and id = $2 returning id",
    )
    .bind(by.organization)
    .bind(id)
    .bind(&new.name)
    .bind(new.day)
    .bind(new.closed)
    .fetch_optional(&mut *tx)
    .await?;
    // Taken back if it is refused. One that is not there is not found, whatever its name.
    if id.is_some() {
        check_other_activity(&mut tx, by.organization, &new, id).await?;
    }
    done(tx, &by, id, Kind::ActivityChanged, detail).await
}

async fn delete_activity(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Item { id }): Path<Item>,
) -> Result<Json<Made>> {
    let used = concat!(
        "select ",
        used!(activities),
        " from activities v where organization_id = $1 and id = $2"
    );
    let delete = "delete from activities v where organization_id = $1 and id = $2
                  returning jsonb_build_object('name', name, 'day', day, 'closed', closed)";
    delete_unused(&state, &by, id, (used, delete), Kind::ActivityDeleted).await
}
