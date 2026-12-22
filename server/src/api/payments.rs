//! Paying back outlays: one payment of one or more, each in full.

use axum::{Router, extract::State, http::StatusCode, routing::post};
use serde::Deserialize;
use serde_json::json;
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use super::{
    Json, bank,
    books::{begin, check_account},
    entries::{Recorded, again, check_day, next_number, recorded, settle},
};
use crate::{
    AppState,
    auth::Treasurer,
    changes::{self, Kind},
    error::{Error, Result},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/organizations/{organization}/payments", post(pay))
}

const MAX_OUTLAYS: usize = 50;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewPayment {
    /// As of a new entry.
    id: Uuid,
    day: Date,
    account: Uuid,
    outlays: Vec<Uuid>,
    /// The transaction of the bank that it is.
    bank_line: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct Outlay {
    id: Uuid,
    number: i32,
    description: String,
    party: String,
    amount: i64,
    day: Date,
    reversed: bool,
    paid: bool,
}

/// The outlays of `ids`, if all of them are to be paid.
async fn unpaid(tx: &mut PgConnection, organization: Uuid, ids: &[Uuid]) -> Result<Vec<Outlay>> {
    let outlays: Vec<Outlay> = sqlx::query_as(
        "select e.id, e.number, e.day, e.description, e.party, -p.amount as amount,
                exists (select from entries x where x.reverses = e.id) as reversed,
                exists (select from settlements s where s.outlay_id = e.id) as paid
         from entries e join postings p on p.entry_id = e.id and p.line = 0
         where e.organization_id = $1 and e.id = any ($2) and e.kind = 'outlay'
         order by e.number",
    )
    .bind(organization)
    .bind(ids)
    .fetch_all(tx)
    .await?;
    if outlays.len() != ids.len() {
        return Err(Error::NotFound);
    }
    if outlays.iter().any(|outlay| outlay.reversed) {
        return Err(Error::Conflict("already_reversed"));
    }
    if outlays.iter().any(|outlay| outlay.paid) {
        return Err(Error::Conflict("is_paid"));
    }
    Ok(outlays)
}

async fn pay(
    State(state): State<AppState>,
    by: Treasurer,
    Json(mut new): Json<NewPayment>,
) -> Result<(StatusCode, Json<Recorded>)> {
    new.outlays.sort_unstable();
    new.outlays.dedup();
    if new.outlays.is_empty() || new.outlays.len() > MAX_OUTLAYS {
        return Err(Error::invalid("outlays", "required"));
    }
    let mut tx = begin(&state, &by).await?;
    if let Some(entry) = recorded(&mut tx, &by, new.id).await? {
        let mut settles: Vec<Uuid> = entry.settles.iter().map(|outlay| outlay.id).collect();
        settles.sort_unstable();
        let same = entry.kind == "payment"
            && entry.day == new.day
            && entry.account == Some(new.account)
            && settles == new.outlays;
        return again(&entry, same);
    }
    check_day(&mut tx, by.organization, new.day).await?;
    check_account(&mut tx, by.organization, new.account).await?;
    let outlays = unpaid(&mut tx, by.organization, &new.outlays).await?;
    if outlays.iter().any(|outlay| outlay.day > new.day) {
        return Err(Error::invalid("day", "paid_before"));
    }
    let number = next_number(&mut tx, by.organization).await?;
    let description = outlays
        .iter()
        .map(|outlay| outlay.description.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let party = outlays[0].party.as_str();
    let party = Some(party).filter(|party| outlays.iter().all(|outlay| outlay.party == *party));
    sqlx::query(
        "insert into entries (id, organization_id, number, kind, day, description, party,
                              created_by)
         values ($1, $2, $3, 'payment', $4, $5, $6, $7)",
    )
    .bind(new.id)
    .bind(by.organization)
    .bind(number)
    .bind(new.day)
    .bind(description)
    .bind(party)
    .bind(by.id)
    .execute(&mut *tx)
    .await?;
    let total: i64 = outlays.iter().map(|outlay| outlay.amount).sum();
    sqlx::query(
        "insert into postings (entry_id, organization_id, line, account_id, amount)
         select $1, $2, 0, $3, $4
         union all
         select $1, $2, paid.line, a.id, paid.amount
         from unnest($5::bigint[]) with ordinality as paid (amount, line), accounts a
         where a.organization_id = $2 and a.kind = 'owed'",
    )
    .bind(new.id)
    .bind(by.organization)
    .bind(new.account)
    .bind(-total)
    .bind(
        outlays
            .iter()
            .map(|outlay| outlay.amount)
            .collect::<Vec<_>>(),
    )
    .execute(&mut *tx)
    .await?;
    for outlay in &outlays {
        settle(&mut tx, by.organization, new.id, outlay.id).await?;
    }
    if let Some(line) = new.bank_line {
        bank::link(&mut tx, &by, line, new.id).await?;
    }
    let numbers: Vec<i32> = outlays.iter().map(|outlay| outlay.number).collect();
    let detail = json!({ "entry": new.id, "number": number, "pays": numbers });
    changes::add(&mut tx, by.organization, by.id, Kind::EntryPosted, detail).await?;
    tx.commit().await?;
    let recorded = Recorded { id: new.id, number };
    Ok((StatusCode::CREATED, Json(recorded)))
}
