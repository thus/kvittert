//! That what is there from before is kept as the database is migrated.

use super::*;

/// What `sql` gives as text, in a database with all of `MIGRATOR` up to
/// `version`, `before`, and then the rest.
async fn migrated(version: i64, before: &str, sql: &str) -> Vec<String> {
    let url = env::var("KVITTERT_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://kvittert:kvittert@127.0.0.1:5504/postgres".to_owned());
    let options: PgConnectOptions = url.parse().unwrap();
    let mut admin = options.connect().await.unwrap();
    let name = format!("kvittert_test_{}", Uuid::new_v4().simple());
    sqlx::raw_sql(AssertSqlSafe(format!("create database {name}")))
        .execute(&mut admin)
        .await
        .unwrap();
    let db = PgPool::connect_with(options.database(&name)).await.unwrap();
    MIGRATOR.run_to(version, &db).await.unwrap();
    sqlx::raw_sql(AssertSqlSafe(before.to_owned()))
        .execute(&db)
        .await
        .unwrap();
    MIGRATOR.run(&db).await.unwrap();
    let told = sqlx::query_scalar(AssertSqlSafe(sql.to_owned()))
        .fetch_all(&db)
        .await
        .unwrap();
    db.close().await;
    sqlx::raw_sql(AssertSqlSafe(format!("drop database {name} with (force)")))
        .execute(&mut admin)
        .await
        .unwrap();
    admin.close().await.unwrap();
    told
}

#[tokio::test]
async fn accounts_and_categories_are_numbered() {
    let told = migrated(
        2,
        "with o as (insert into organizations (name) values ('FAU') returning id),
              a as (insert into accounts (organization_id, kind, name, opening)
                    select o.id, a.kind, a.name, 100
                    from o, (values ('bank', 'Drift'), ('bank', 'Bruk'), ('savings', 'Spare'),
                                    ('vipps', 'Vipps'), ('cash', 'Skyldige utlegg'))
                         as a (kind, name)),
              e as (insert into events (organization_id, name, day)
                    select id, 'Høstfest', '2026-10-16' from o)
         insert into categories (organization_id, kind, name)
         select o.id, c.kind, c.name
         from o, (values ('income', 'Kiosk'), ('expense', 'Mat'), ('expense', 'Leie'))
              as c (kind, name)",
        "select number || ' ' || name || ' ' || opening from accounts
         union all select number || ' ' || name from categories
         union all select name || ' ' || day from activities
         order by 1",
    )
    .await;
    assert_eq!(
        told,
        [
            "1900 Skyldige utlegg 100",
            "1920 Bruk 100",
            "1921 Drift 100",
            "1930 Spare 100",
            "1970 Vipps 100",
            "2910 Skyldige utlegg (gjeld) 0",
            "3010 Kiosk",
            "4010 Leie",
            "4020 Mat",
            "Høstfest 2026-10-16",
        ]
    );
}
