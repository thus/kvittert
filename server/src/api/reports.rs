//! What a year came to: of each category, account and activity. The entries
//! themselves are told of in entries.rs.

use axum::{Router, extract::State, routing::get};
use serde::Serialize;
use time::Date;
use uuid::Uuid;

use super::{Json, Path};
use crate::{
    AppState,
    auth::Member,
    error::{Error, Result},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/organizations/{organization}/reports/{year}", get(report))
}

#[derive(serde::Deserialize)]
struct Year {
    /// That it begins in.
    year: i32,
}

#[derive(Serialize)]
struct Report {
    from: Date,
    to: Date,
    categories: Vec<OfCategory>,
    accounts: Vec<OfAccount>,
    activities: Vec<OfActivity>,
    /// What was planned, in the same way.
    budget: Vec<OfActivity>,
}

/// What came in is more than nothing, and what went out less.
#[derive(Serialize, sqlx::FromRow)]
struct OfCategory {
    category: Uuid,
    amount: i64,
    /// In the year before.
    before: i64,
}

#[derive(Serialize, sqlx::FromRow)]
struct OfAccount {
    account: Uuid,
    /// As the year begins, and after its last day.
    opening: i64,
    closing: i64,
}

/// As of a category, for the part of it that is of an activity, or of none.
#[derive(Serialize, sqlx::FromRow)]
struct OfActivity {
    activity: Option<Uuid>,
    category: Uuid,
    amount: i64,
}

async fn report(
    State(state): State<AppState>,
    by: Member,
    Path(Year { year }): Path<Year>,
) -> Result<Json<Report>> {
    if !(2000..=2100).contains(&year) {
        return Err(Error::NotFound);
    }
    let mut tx = state.db.begin().await?;
    // For all of it to be of the same moment.
    sqlx::query("set transaction isolation level repeatable read, read only")
        .execute(&mut *tx)
        .await?;
    let (before, from, next): (Date, Date, Date) = sqlx::query_as(
        "select make_date($2 - 1, month, 1), make_date($2, month, 1), make_date($2 + 1, month, 1)
         from (select extract(month from begins)::integer as month
               from organizations where id = $1) o",
    )
    .bind(by.organization)
    .bind(year)
    .fetch_one(&mut *tx)
    .await?;
    let categories = sqlx::query_as(
        "select p.category_id as category,
                coalesce(-sum(p.amount) filter (where e.day >= $3), 0)::bigint as amount,
                coalesce(-sum(p.amount) filter (where e.day < $3), 0)::bigint as before
         from postings p
              join entries e on e.id = p.entry_id
              join categories c on c.id = p.category_id
         where p.organization_id = $1 and e.day >= $2 and e.day < $4
         group by p.category_id, c.number
         order by c.number",
    )
    .bind(by.organization)
    .bind(before)
    .bind(from)
    .bind(next)
    .fetch_all(&mut *tx)
    .await?;
    let accounts = sqlx::query_as(
        "select a.id as account,
                (a.opening + coalesce(sum(e.amount) filter (where e.day < $2), 0))::bigint
                    as opening,
                (a.opening + coalesce(sum(e.amount), 0))::bigint as closing
         from accounts a
              left join (select p.account_id, p.amount, e.day
                         from postings p join entries e on e.id = p.entry_id
                         where p.organization_id = $1 and e.day < $3) e on e.account_id = a.id
         where a.organization_id = $1
         group by a.id
         order by a.number",
    )
    .bind(by.organization)
    .bind(from)
    .bind(next)
    .fetch_all(&mut *tx)
    .await?;
    let activities = sqlx::query_as(
        "select p.activity_id as activity, p.category_id as category,
                -sum(p.amount)::bigint as amount
         from postings p
              join entries e on e.id = p.entry_id
              join categories c on c.id = p.category_id
         where p.organization_id = $1 and e.day >= $2 and e.day < $3
         group by p.activity_id, p.category_id, c.number
         order by c.number",
    )
    .bind(by.organization)
    .bind(from)
    .bind(next)
    .fetch_all(&mut *tx)
    .await?;
    let budget = sqlx::query_as(
        "select b.activity_id as activity, b.category_id as category,
                case c.kind when 'income' then b.amount else -b.amount end as amount
         from budget_lines b join categories c on c.id = b.category_id
         where b.organization_id = $1 and b.year = $2
         order by c.number",
    )
    .bind(by.organization)
    .bind(year)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let to = next.previous_day().unwrap_or(next);
    Ok(Json(Report {
        from,
        to,
        categories,
        accounts,
        activities,
        budget,
    }))
}
