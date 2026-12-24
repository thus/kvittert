//! What is planned for a year, beside what came of it.

use super::{books::Books, *};

impl Books<'_> {
    async fn plan(&self, year: i32, lines: &Value, was: &Value) -> Answer {
        let path = format!("{}/years/{year}/budget", self.path);
        let new = json!({"lines": lines, "was": was});
        self.app.put(&self.kari, &path, new).await
    }

    async fn planned(&self, year: i32) -> Value {
        self.get(&format!("reports/{year}")).await["budget"].clone()
    }
}

#[tokio::test]
async fn a_budget_is_of_a_category_with_or_without_an_activity() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let none = json!([]);
        assert_eq!(books.planned(2026).await, none);
        assert_eq!(books.get("books").await["budgets"], none);
        let first = json!([
            {"category": books.food, "activity": books.fair, "amount": 800_000},
            {"category": books.sales, "activity": books.fair, "amount": 1_200_000},
            {"category": books.food, "activity": null, "amount": 500_000},
        ]);
        books.plan(2026, &first, &none).await.ok();
        // Asked for again, as the answer never came.
        books.plan(2026, &first, &none).await.ok();
        let told = books.planned(2026).await;
        assert_eq!(told.as_array().unwrap().len(), 3);
        // What goes out is less than nothing, as in the accounts.
        assert_eq!(told[0]["category"], json!(books.sales));
        assert_eq!(told[0]["amount"], 1_200_000);
        let sum: i64 = told
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line["amount"].as_i64().unwrap())
            .sum();
        assert_eq!(sum, 1_200_000 - 800_000 - 500_000);
        // The accounts are as they were, and so are other years.
        assert_eq!(books.balance().await, 100_000);
        assert_eq!(books.get("reports/2026").await["categories"], none);
        assert_eq!(books.planned(2027).await, none);
        assert_eq!(books.get("books").await["budgets"], json!([2026]));

        // Someone else's change is not undone by one who has not seen it.
        let second = json!([{"category": books.food, "activity": null, "amount": 1}]);
        books
            .plan(2026, &second, &none)
            .await
            .refused(409, "budget_changed");
        books.plan(2026, &second, &first).await.ok();
        // The next year is planned before it begins.
        books.plan(2027, &second, &none).await.ok();
        assert_eq!(books.get("books").await["budgets"], json!([2026, 2027]));

        // Without any, it is as if there never was one, but for the log.
        books.plan(2026, &none, &second).await.ok();
        books.plan(2027, &none, &second).await.ok();
        assert_eq!(books.get("books").await["budgets"], none);
        let logged: i64 =
            sqlx::query_scalar("select count(*) from changes where kind = 'budget_set'")
                .fetch_one(&app.db)
                .await
                .unwrap();
        assert_eq!(logged, 5);
    })
    .await;
}

#[tokio::test]
async fn a_budget_that_makes_no_sense_is_refused() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let none = json!([]);
        let line = |category: &str, activity: Value, amount: i64| json!({"category": category, "activity": activity, "amount": amount});
        // Of another organization, whose food is not of this one.
        let other = app.another_organization(&books.ada).await;
        let member = format!("{other}/members/{}", app.id(&books.ada).await);
        app.put(&books.ada, &member, roles([true, true])).await.ok();
        let theirs = json!({"number": 4010, "kind": "expense", "name": "Mat"});
        let theirs = app
            .post(&books.ada, &format!("{other}/categories"), theirs)
            .await;
        let theirs = theirs.ok().json()["id"].as_str().unwrap().to_owned();
        for (lines, code) in [
            (json!([line(&books.food, Value::Null, 0)]), "not_an_amount"),
            (json!([line(&books.food, Value::Null, -5)]), "not_an_amount"),
            (
                json!([line(&books.food, Value::Null, 1), line(&books.food, Value::Null, 2)]),
                "budgeted_twice",
            ),
            (json!([line(&theirs, Value::Null, 1)]), "unknown"),
            (json!([line(&books.food, json!(Uuid::new_v4()), 1)]), "unknown"),
            (
                json!(vec![line(&books.food, Value::Null, 1); 501]),
                "too_many",
            ),
        ] {
            books.plan(2026, &lines, &none).await.refused(422, code);
        }
        let lines = json!([line(&books.food, Value::Null, 1)]);
        books
            .plan(2025, &lines, &none)
            .await
            .refused(404, "not_found");
        assert_eq!(books.planned(2026).await, none);
    })
    .await;
}

#[tokio::test]
async fn what_is_planned_with_is_kept_until_it_no_longer_is() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let none = json!([]);
        let lines = json!([{"category": books.food, "activity": books.fair, "amount": 100}]);
        books.plan(2026, &lines, &none).await.ok();
        let told = books.get("books").await;
        assert_eq!(told["settled"], true);
        assert_eq!(told["used"], false);
        let settings = json!({"prefix": "FAU", "begins": "2025-08-01"});
        let path = format!("{}/settings", books.path);
        app.put(&books.kari, &path, settings.clone())
            .await
            .refused(409, "in_use");
        let items = [
            format!("{}/categories/{}", books.path, books.food),
            format!("{}/activities/{}", books.path, books.fair),
        ];
        for item in &items {
            app.call(&books.kari, Method::DELETE, item, Value::Null)
                .await
                .refused(409, "item_used");
        }
        books.plan(2026, &none, &lines).await.ok();
        for item in &items {
            app.call(&books.kari, Method::DELETE, item, Value::Null)
                .await
                .ok();
        }
        app.put(&books.kari, &path, settings).await.ok();
    })
    .await;
}

#[tokio::test]
async fn the_budget_of_a_closed_year_stays() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let settings = json!({"prefix": "FAU", "begins": "2024-08-01"});
        app.put(&books.kari, &format!("{}/settings", books.path), settings)
            .await
            .ok();
        let none = json!([]);
        let lines = json!([{"category": books.food, "activity": null, "amount": 100}]);
        books.plan(2024, &lines, &none).await.ok();
        books.post("years/2024/closing", Value::Null).await.ok();
        books
            .plan(2024, &none, &lines)
            .await
            .refused(409, "year_closed");
        for sql in [
            "update budget_lines set amount = 5",
            "update budget_lines set year = 2025",
            "delete from budget_lines",
            "insert into budget_lines (organization_id, year, category_id, amount)
             select organization_id, 2024, id, 5 from categories where kind = 'income'",
        ] {
            assert!(sqlx::query(sql).execute(&app.db).await.is_err(), "{sql}");
        }
        books.plan(2025, &lines, &none).await.ok();
        assert_eq!(books.planned(2024).await[0]["amount"], -100);
    })
    .await;
}
