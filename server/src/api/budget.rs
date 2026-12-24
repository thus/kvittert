//! What is planned for a year, if anything. Reports tell of it beside what
//! came of it.

use axum::{Router, extract::State, http::StatusCode, routing::put};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{
    Json, Path,
    books::{self, MOST},
    years::{self, Year},
};
use crate::{
    AppState,
    auth::Treasurer,
    changes::{self, Kind},
    error::{Error, Result},
};

const MAX_LINES: usize = 500;

pub(super) fn routes() -> Router<AppState> {
    Router::new().route(
        "/organizations/{organization}/years/{year}/budget",
        put(set),
    )
}

/// An amount of a category, for an activity or for none. It is more than
/// nothing, whichever way the money goes.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize, sqlx::FromRow)]
struct Line {
    category: Uuid,
    activity: Option<Uuid>,
    amount: i64,
}

#[derive(Deserialize)]
struct NewBudget {
    /// All of it: none takes the budget away.
    lines: Vec<Line>,
    /// What was there as one began, so that nobody else's change is undone.
    was: Vec<Line>,
}

async fn planned(tx: &mut PgConnection, organization: Uuid, year: i32) -> Result<Vec<Line>> {
    let mut lines: Vec<Line> = sqlx::query_as(
        "select category_id as category, activity_id as activity, amount from budget_lines
         where organization_id = $1 and year = $2",
    )
    .bind(organization)
    .bind(year)
    .fetch_all(tx)
    .await?;
    lines.sort_unstable();
    Ok(lines)
}

async fn set(
    State(state): State<AppState>,
    by: Treasurer,
    Path(Year { year }): Path<Year>,
    Json(mut new): Json<NewBudget>,
) -> Result<StatusCode> {
    if new.lines.len() > MAX_LINES {
        return Err(Error::invalid("lines", "too_many"));
    }
    if new
        .lines
        .iter()
        .any(|line| !(1..=MOST).contains(&line.amount))
    {
        return Err(Error::invalid("lines", "not_an_amount"));
    }
    new.lines.sort_unstable();
    new.was.sort_unstable();
    if new
        .lines
        .windows(2)
        .any(|pair| (pair[0].category, pair[0].activity) == (pair[1].category, pair[1].activity))
    {
        return Err(Error::invalid("lines", "budgeted_twice"));
    }

    let mut tx = books::begin(&state, &by).await?;
    let closed = years::standing(&mut tx, by.organization, year)
        .await?
        .closed();
    let now = planned(&mut tx, by.organization, year).await?;
    if now == new.lines {
        // Nothing to change, or asked for twice.
        return Ok(StatusCode::NO_CONTENT);
    }
    if closed {
        return Err(Error::Conflict("year_closed"));
    }
    if now != new.was {
        return Err(Error::Conflict("budget_changed"));
    }
    sqlx::query("delete from budget_lines where organization_id = $1 and year = $2")
        .bind(by.organization)
        .bind(year)
        .execute(&mut *tx)
        .await?;
    let made = sqlx::query(
        "insert into budget_lines (organization_id, year, category_id, activity_id, amount)
         select $1, $2, c.id, v.id, n.amount
         from unnest($3::uuid[], $4::uuid[], $5::bigint[]) as n (category, activity, amount)
              join categories c on c.organization_id = $1 and c.id = n.category
              left join activities v on v.organization_id = $1 and v.id = n.activity
         where n.activity is null or v.id is not null",
    )
    .bind(by.organization)
    .bind(year)
    .bind(
        new.lines
            .iter()
            .map(|line| line.category)
            .collect::<Vec<_>>(),
    )
    .bind(
        new.lines
            .iter()
            .map(|line| line.activity)
            .collect::<Vec<_>>(),
    )
    .bind(new.lines.iter().map(|line| line.amount).collect::<Vec<_>>())
    .execute(&mut *tx)
    .await?;
    if usize::try_from(made.rows_affected()).ok() != Some(new.lines.len()) {
        return Err(Error::invalid("lines", "unknown"));
    }
    let detail = json!({ "year": year, "lines": new.lines });
    changes::add(&mut tx, by.organization, by.id, Kind::BudgetSet, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
