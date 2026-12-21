//! What entries are recorded with: accounts, categories and events, and what
//! the accounts begin with. None is deleted, so that what refers to it stays
//! whole; accounts and categories are closed instead.

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, Postgres, Transaction};
use time::Date;
use uuid::Uuid;

use super::{Json, Path, Right, line};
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
            put(change_account),
        )
        .route(
            "/organizations/{organization}/categories",
            post(make_category),
        )
        .route(
            "/organizations/{organization}/categories/{id}",
            put(change_category),
        )
        .route("/organizations/{organization}/events", post(make_event))
        .route(
            "/organizations/{organization}/events/{id}",
            put(change_event),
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

#[derive(Clone, Copy, Debug, Deserialize, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
enum AccountKind {
    Bank,
    Savings,
    Vipps,
    Cash,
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
    accounts: Vec<Account>,
    categories: Vec<Category>,
    events: Vec<Event>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Settings {
    prefix: String,
    /// The first day of the accounts, and of a year.
    begins: Date,
    /// Whether anything is recorded, so that neither can change.
    used: bool,
    today: Date,
}

#[derive(Serialize, sqlx::FromRow)]
struct Account {
    id: Uuid,
    kind: AccountKind,
    name: String,
    opening: i64,
    closed: bool,
    balance: i64,
}

#[derive(Serialize, sqlx::FromRow)]
struct Category {
    id: Uuid,
    kind: Direction,
    name: String,
    closed: bool,
}

#[derive(Serialize, sqlx::FromRow)]
struct Event {
    id: Uuid,
    name: String,
    day: Date,
    income: i64,
    expenses: i64,
}

/// All of it but the entries, for everyone who has access.
async fn books(State(state): State<AppState>, by: Member) -> Result<Json<Books>> {
    let settings = sqlx::query_as(
        "select prefix, begins, last_number > 0 as used,
                (now() at time zone 'Europe/Oslo')::date as today
         from organizations where id = $1",
    )
    .bind(by.organization)
    .fetch_one(&state.db)
    .await?;
    let accounts = sqlx::query_as(
        r#"select a.id, a.kind, a.name, a.opening, a.closed,
                  (a.opening + coalesce(sum(p.amount), 0))::bigint as balance
           from accounts a left join postings p on p.account_id = a.id
           where a.organization_id = $1
           group by a.id
           order by array_position(array['bank', 'savings', 'vipps', 'cash'], a.kind),
                    a.name collate "nb-x-icu", a.id"#,
    )
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    let categories = sqlx::query_as(
        r#"select id, kind, name, closed from categories where organization_id = $1
           order by name collate "nb-x-icu", id"#,
    )
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    let events = sqlx::query_as(
        r#"select e.id, e.name, e.day,
                  coalesce(-sum(p.amount) filter (where c.kind = 'income'), 0)::bigint as income,
                  coalesce(sum(p.amount) filter (where c.kind = 'expense'), 0)::bigint as expenses
           from events e
                left join postings p on p.event_id = e.id
                left join categories c on c.id = p.category_id
           where e.organization_id = $1
           group by e.id
           order by e.day desc, e.name collate "nb-x-icu", e.id"#,
    )
    .bind(by.organization)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(Books {
        settings,
        accounts,
        categories,
        events,
    }))
}

#[derive(Deserialize)]
struct NewSettings {
    prefix: String,
    begins: Date,
}

/// Neither can change once something is recorded: its ID is in the bank.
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
        "update organizations set prefix = $2, begins = $3 where id = $1 and last_number = 0",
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

/// Names are of one thing each.
fn taken(error: sqlx::Error) -> Error {
    if error
        .as_database_error()
        .is_some_and(sqlx::error::DatabaseError::is_unique_violation)
    {
        Error::Conflict("name_taken")
    } else {
        error.into()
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

#[derive(Deserialize)]
struct NewAccount {
    kind: AccountKind,
    name: String,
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
        let detail = json!({
            "kind": self.kind,
            "name": self.name,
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
    let mut tx = begin(&state, &by).await?;
    let id = sqlx::query_scalar(
        "insert into accounts (organization_id, kind, name, opening, closed)
         values ($1, $2, $3, $4, $5) returning id",
    )
    .bind(by.organization)
    .bind(new.kind)
    .bind(&new.name)
    .bind(new.opening)
    .bind(new.closed)
    .fetch_optional(&mut *tx)
    .await
    .map_err(taken)?;
    let made = done(tx, &by, id, Kind::AccountMade, detail).await?;
    Ok((StatusCode::CREATED, made))
}

async fn change_account(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Item { id }): Path<Item>,
    Json(new): Json<NewAccount>,
) -> Result<Json<Made>> {
    let (new, detail) = new.checked()?;
    let mut tx = begin(&state, &by).await?;
    let id = sqlx::query_scalar(
        "update accounts set kind = $3, name = $4, opening = $5, closed = $6
         where organization_id = $1 and id = $2 returning id",
    )
    .bind(by.organization)
    .bind(id)
    .bind(new.kind)
    .bind(&new.name)
    .bind(new.opening)
    .bind(new.closed)
    .fetch_optional(&mut *tx)
    .await
    .map_err(taken)?;
    done(tx, &by, id, Kind::AccountChanged, detail).await
}

#[derive(Deserialize)]
struct NewCategory {
    kind: Direction,
    name: String,
}

async fn make_category(
    State(state): State<AppState>,
    by: Treasurer,
    Json(new): Json<NewCategory>,
) -> Result<(StatusCode, Json<Made>)> {
    let name = line("name", &new.name, MAX_NAME)?;
    let mut tx = begin(&state, &by).await?;
    let id = sqlx::query_scalar(
        "insert into categories (organization_id, kind, name) values ($1, $2, $3) returning id",
    )
    .bind(by.organization)
    .bind(new.kind)
    .bind(&name)
    .fetch_optional(&mut *tx)
    .await
    .map_err(taken)?;
    let detail = json!({ "kind": new.kind, "name": name });
    let made = done(tx, &by, id, Kind::CategoryMade, detail).await?;
    Ok((StatusCode::CREATED, made))
}

/// Not of the other kind, which what is recorded with it is not.
#[derive(Deserialize)]
struct CategoryChange {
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
    let id = sqlx::query_scalar(
        "update categories set name = $3, closed = $4
         where organization_id = $1 and id = $2 returning id",
    )
    .bind(by.organization)
    .bind(id)
    .bind(&name)
    .bind(new.closed)
    .fetch_optional(&mut *tx)
    .await
    .map_err(taken)?;
    let detail = json!({ "name": name, "closed": new.closed });
    done(tx, &by, id, Kind::CategoryChanged, detail).await
}

#[derive(Deserialize)]
struct NewEvent {
    name: String,
    day: Date,
}

impl NewEvent {
    fn checked(mut self) -> Result<(Self, serde_json::Value)> {
        self.name = line("name", &self.name, MAX_NAME)?;
        if !(2000..=2100).contains(&self.day.year()) {
            return Err(Error::invalid("day", "not_a_day"));
        }
        let detail = json!({ "name": self.name, "day": self.day });
        Ok((self, detail))
    }
}

/// Refuses `new` if there is another as it: most likely it is the same, which
/// was made though the answer never came. `id` is of the one that changes.
async fn check_other_event(
    tx: &mut PgConnection,
    organization: Uuid,
    new: &NewEvent,
    id: Option<Uuid>,
) -> Result<()> {
    let same: bool = sqlx::query_scalar(
        "select exists (select from events
                        where organization_id = $1 and lower(name) = lower($2) and day = $3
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

async fn make_event(
    State(state): State<AppState>,
    by: Treasurer,
    Json(new): Json<NewEvent>,
) -> Result<(StatusCode, Json<Made>)> {
    let (new, detail) = new.checked()?;
    let mut tx = begin(&state, &by).await?;
    check_other_event(&mut tx, by.organization, &new, None).await?;
    let id = sqlx::query_scalar(
        "insert into events (organization_id, name, day) values ($1, $2, $3) returning id",
    )
    .bind(by.organization)
    .bind(&new.name)
    .bind(new.day)
    .fetch_optional(&mut *tx)
    .await?;
    let made = done(tx, &by, id, Kind::EventMade, detail).await?;
    Ok((StatusCode::CREATED, made))
}

async fn change_event(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Item { id }): Path<Item>,
    Json(new): Json<NewEvent>,
) -> Result<Json<Made>> {
    let (new, detail) = new.checked()?;
    let mut tx = begin(&state, &by).await?;
    let id: Option<Uuid> = sqlx::query_scalar(
        "update events set name = $3, day = $4
         where organization_id = $1 and id = $2 returning id",
    )
    .bind(by.organization)
    .bind(id)
    .bind(&new.name)
    .bind(new.day)
    .fetch_optional(&mut *tx)
    .await?;
    // Taken back if it is refused. One that is not there is not found, whatever its name.
    if id.is_some() {
        check_other_event(&mut tx, by.organization, &new, id).await?;
    }
    done(tx, &by, id, Kind::EventChanged, detail).await
}
