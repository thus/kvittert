//! Closing a year, and opening it again.

use super::{
    books::{Books, with},
    *,
};

/// The routes of closing and opening a year.
fn closing(year: i32) -> String {
    format!("years/{year}/closing")
}
fn opening(year: i32) -> String {
    format!("years/{year}/opening")
}

impl<'a> Books<'a> {
    /// As `new`, but with two years that are over.
    async fn since_2024(app: &'a App) -> Self {
        let books = Self::new(app).await;
        let settings = json!({"prefix": "FAU", "begins": "2024-08-01"});
        let path = format!("{}/settings", books.path);
        app.put(&books.kari, &path, settings).await.ok();
        books
    }

    async fn close(&self, year: i32) -> Answer {
        self.post(&closing(year), Value::Null).await
    }

    async fn open(&self, year: i32) -> Answer {
        let path = format!("{}/{}", self.path, opening(year));
        let why = json!({"reason": "Glemt faktura"});
        self.app.post(&self.ada, &path, why).await
    }

    /// An expense of `amount` on `day`.
    async fn spend(&self, day: &str, amount: i64) -> String {
        self.record(with(self.expense(amount), "day", json!(day)))
            .await
    }

    /// Uploads `lines` of day and amount, and what the bank had on a day.
    async fn told(&self, lines: &[(&str, i64)], (day, balance): (&str, i64)) {
        let lines: Vec<Value> = lines
            .iter()
            .map(|(day, amount)| json!({"day": day, "description": "Kiwi", "amount": amount}))
            .collect();
        let new = json!({"file": "dnb.csv", "accounts": [{
            "account": self.bank,
            "balance": {"day": day, "amount": balance},
            "lines": lines,
        }]});
        self.post("bank", new).await.ok();
    }

    /// Has `entry` be what records the transaction of `day`.
    async fn link(&self, day: &str, entry: &str) {
        let bank = self.get("bank").await;
        let lines = bank["lines"].as_array().unwrap();
        let line = lines.iter().find(|line| line["day"] == day).unwrap();
        let path = format!("{}/bank/{}", self.path, line["id"].as_str().unwrap());
        let new = json!({"entry": entry, "skipped": false});
        self.app.put(&self.kari, &path, new).await.ok();
    }

    async fn apart(&self, year: i32) -> Value {
        self.get(&closing(year)).await["accounts"][0]["apart"].clone()
    }
}

#[tokio::test]
async fn years_are_closed_in_order_and_opened_the_other_way() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        assert_eq!(books.get("books").await["open"], "2024-08-01");
        books.close(2025).await.refused(409, "year_before_open");
        for (year, status, code) in [
            (2023, 404, "not_found"),
            (1999, 404, "not_found"),
            (2090, 409, "year_not_over"),
        ] {
            books.close(year).await.refused(status, code);
        }
        books.close(2024).await.ok();
        // Asked for again, as the answer never came.
        books.close(2024).await.ok();
        books.close(2025).await.ok();
        let told = books.get("books").await;
        assert_eq!(told["open"], "2026-08-01");
        assert_eq!(told["settled"], true);
        assert_eq!(told["closings"][0]["year"], 2025);
        assert_eq!(told["closings"][0]["by"], "kari");
        assert_eq!(told["closings"][1]["year"], 2024);

        books.open(2024).await.refused(409, "year_after_closed");
        // One that is open is so already.
        books.open(2026).await.ok();
        books.open(2020).await.refused(404, "not_found");
        let path = format!("{}/{}", books.path, opening(2025));
        app.post(&books.ada, &path, json!({"reason": " "}))
            .await
            .refused(422, "required");
        books.open(2025).await.ok();
        assert_eq!(books.get("books").await["open"], "2025-08-01");
        let logged: Vec<String> = sqlx::query_scalar(
            "select kind || ' ' || detail::text from changes where kind like 'year%' order by id",
        )
        .fetch_all(&app.db)
        .await
        .unwrap();
        assert_eq!(
            logged,
            [
                r#"year_closed {"year": 2024}"#,
                r#"year_closed {"year": 2025}"#,
                r#"year_opened {"year": 2025, "reason": "Glemt faktura"}"#,
            ]
        );
    })
    .await;
}

#[tokio::test]
async fn only_treasurers_close_and_only_administrators_open() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        let (closing, opening) = (closing(2024), opening(2024));
        let [closing, opening] = [closing, opening].map(|route| format!("{}/{route}", books.path));
        app.post(&books.ada, &closing, Value::Null)
            .await
            .refused(403, "not_allowed");
        app.get(&books.ada, &closing)
            .await
            .refused(403, "not_allowed");
        books.close(2024).await.ok();
        app.post(&books.kari, &opening, json!({"reason": "Glemt"}))
            .await
            .refused(403, "not_allowed");
    })
    .await;
}

#[tokio::test]
async fn nothing_of_a_closed_year_changes() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        let old = books.spend("2025-07-31", 500).await;
        let outlay = with(books.expense(700), "kind", json!("outlay"));
        let outlay = with(outlay, "day", json!("2025-07-30"));
        let outlay = books.record(outlay).await;
        assert_eq!(books.get(&closing(2024)).await["unpaid"], 1);
        assert_eq!(books.get(&closing(2024)).await["withoutReceipt"], 2);
        books.close(2024).await.ok();
        let before = books.get("reports/2024").await;

        // Neither recorded, corrected, reversed nor moved there.
        let late = with(books.expense(1), "day", json!("2025-07-31"));
        books
            .post("entries", late.clone())
            .await
            .refused(422, "year_closed");
        let right = with(books.expense(600), "corrects", json!(old));
        books
            .post("entries", right)
            .await
            .refused(409, "year_closed");
        let undo = json!({"id": Uuid::new_v4(), "reason": "Feil"});
        let undo_old = format!("entries/{old}/reversal");
        books
            .post(&undo_old, undo.clone())
            .await
            .refused(409, "year_closed");
        let wording = format!("{}/entries/{old}/wording", books.path);
        let was = books.get(&format!("entries/{old}")).await;
        let words =
            json!({"description": "Is", "party": null, "noReceipt": "Borte", "was": was});
        app.put(&books.kari, &wording, words.clone())
            .await
            .refused(409, "year_closed");
        let new = books.spend("2025-08-01", 100).await;
        books
            .post("entries", with(late, "corrects", json!(new)))
            .await
            .refused(422, "year_closed");
        let pay = |day: &str| {
            json!({"id": Uuid::new_v4(), "day": day, "account": books.bank, "outlays": [outlay]})
        };
        books
            .post("payments", pay("2025-07-31"))
            .await
            .refused(422, "year_closed");

        // Nor does it begin with another balance.
        let account = |opening: i64| {
            json!({"number": 1920, "kind": "bank", "name": "Drift", "opening": opening,
                   "closed": false, "bankNumber": null})
        };
        let path = format!("{}/accounts/{}", books.path, books.bank);
        app.put(&books.kari, &path, account(5))
            .await
            .refused(409, "year_closed");
        app.put(&books.kari, &path, account(100_000)).await.ok();
        let another = |opening: i64| {
            json!({"number": 1931, "kind": "savings", "name": "Buffer", "opening": opening})
        };
        books
            .post("accounts", another(5))
            .await
            .refused(409, "year_closed");
        books.post("accounts", another(0)).await.ok();
        let settings = json!({"prefix": "FAU", "begins": "2023-08-01"});
        let settings_path = format!("{}/settings", books.path);
        let refused = app.put(&books.kari, &settings_path, settings).await;
        assert_eq!(refused.status, 409);

        // What is owed from it is paid in the next, and a receipt that turns
        // up is added.
        books.post("payments", pay("2025-08-05")).await.ok();
        let receipt = json!({"receipts": [books.receipt().await]});
        books
            .post(&format!("entries/{old}/receipts"), receipt)
            .await
            .ok();
        let after = books.get("reports/2024").await;
        for part in ["balances", "categories", "activities"] {
            assert_eq!(before[part], after[part], "{part}");
        }

        // Until it is opened.
        books.open(2024).await.ok();
        app.put(&books.kari, &wording, words).await.ok();
        books.post(&undo_old, undo).await.ok();
    })
    .await;
}

#[tokio::test]
async fn an_account_with_an_opening_balance_stays_once_a_year_is_closed() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        let make = async |number: i32, opening: i64| {
            let new = json!({"number": number, "kind": "cash", "name": number.to_string(),
                             "opening": opening});
            let made = books.post("accounts", new).await.ok().json();
            format!("{}/accounts/{}", books.path, made["id"].as_str().unwrap())
        };
        let (with_some, with_none) = (make(1901, 5).await, make(1902, 0).await);
        books.close(2024).await.ok();
        let delete = async |path: &str| {
            app.call(&books.kari, Method::DELETE, path, Value::Null)
                .await
        };
        delete(&with_some).await.refused(409, "year_closed");
        delete(&with_none).await.ok();
    })
    .await;
}

#[tokio::test]
async fn a_year_is_closed_only_as_the_bank_has_it() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        assert_eq!(books.apart(2024).await, Value::Null);
        // Paid on the last day, which the bank has some days later. Another is
        // the other way around, and one is of the next year.
        let last = books.spend("2025-07-31", 500).await;
        let early = books.spend("2025-08-01", 40).await;
        books
            .told(
                &[
                    ("2025-07-30", -40),
                    ("2025-08-02", -500),
                    ("2025-08-09", -7),
                ],
                ("2025-08-10", 100_000 - 547),
            )
            .await;
        assert_eq!(books.get(&closing(2024)).await["unrecorded"], 1);
        books.close(2024).await.refused(409, "year_unrecorded");
        books.link("2025-07-30", &early).await;
        // Not known to be the one the bank has.
        assert_eq!(books.apart(2024).await, 500);
        books.close(2024).await.refused(409, "year_apart");
        books.link("2025-08-02", &last).await;
        assert_eq!(books.apart(2024).await, 0);
        assert_eq!(
            books.get(&closing(2024)).await["accounts"][0]["balance"],
            99_500
        );
        let extra = books.spend("2025-06-01", 60).await;
        assert_eq!(books.apart(2024).await, 60);
        books.close(2024).await.refused(409, "year_apart");
        let undo = json!({"id": Uuid::new_v4(), "reason": "To ganger"});
        books
            .post(&format!("entries/{extra}/reversal"), undo)
            .await
            .ok();
        // What is not recorded of the next year is no matter.
        books.close(2024).await.ok();
    })
    .await;
}

#[tokio::test]
async fn a_balance_from_before_the_end_tells_how_it_was_then() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        let known = books.spend("2025-07-20", 40).await;
        books
            .told(&[("2025-07-20", -40)], ("2025-07-20", 99_960))
            .await;
        books.link("2025-07-20", &known).await;
        let account = async || books.get(&closing(2024)).await["accounts"][0].clone();
        assert_eq!(account().await["apart"], 0);
        assert_eq!(account().await["later"], 0);
        // Not known to be wrong, as nothing is told of the days after.
        books.spend("2025-07-25", 7).await;
        let told = account().await;
        assert_eq!(
            (&told["day"], &told["apart"], &told["later"]),
            (&json!("2025-07-20"), &json!(0), &json!(1))
        );
        // But this is, and it tells of what.
        let wrong = books.spend("2025-06-01", 60).await;
        let told = account().await;
        assert_eq!(told["apart"], 60);
        assert_eq!(told["unseen"][0]["id"], json!(wrong));
        assert_eq!(told["unseen"][0]["amount"], -60);
        books.close(2024).await.refused(409, "year_apart");
    })
    .await;
}

#[tokio::test]
async fn a_year_that_matches_does_so_whatever_later_files_leave_out() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        books
            .told(&[("2025-07-31", -40)], ("2025-07-31", 99_960))
            .await;
        // Set aside, which is known.
        let line = books.get("bank").await["lines"][0]["id"].clone();
        let path = format!("{}/bank/{}", books.path, line.as_str().unwrap());
        let aside = json!({"entry": null, "skipped": true});
        app.put(&books.kari, &path, aside).await.ok();
        assert_eq!(books.apart(2024).await, 0);
        books
            .told(&[("2025-12-01", -10)], ("2025-12-01", 5_000))
            .await;
        assert_eq!(books.apart(2024).await, 0);
        books.close(2024).await.ok();
    })
    .await;
}

#[tokio::test]
async fn what_is_set_aside_may_be_in_the_accounts_otherwise() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        let aside = async |day: &str| {
            let lines = books.get("bank").await["lines"].clone();
            let lines = lines.as_array().unwrap();
            let line = lines.iter().find(|line| line["day"] == day).unwrap();
            let path = format!("{}/bank/{}", books.path, line["id"].as_str().unwrap());
            let new = json!({"entry": null, "skipped": true});
            app.put(&books.kari, &path, new).await.ok();
        };
        // The one the opening balance is less already, and one told of twice.
        books
            .told(&[("2024-08-02", -500)], ("2024-08-02", 100_000))
            .await;
        aside("2024-08-02").await;
        assert_eq!(books.apart(2024).await, 0);
        let bought = books.spend("2025-06-10", 500).await;
        books
            .told(&[("2025-06-10", -500)], ("2025-07-31", 99_500))
            .await;
        books.link("2025-06-10", &bought).await;
        books
            .told(&[("2025-06-11", -500)], ("2025-07-31", 99_500))
            .await;
        aside("2025-06-11").await;
        assert_eq!(books.apart(2024).await, 0);

        // Of one day, the last that was told is right, as what someone writes.
        let new = json!({"file": "dnb.csv", "accounts": [{
            "account": books.bank,
            "balance": {"day": "2025-07-31", "amount": 99_450},
            "written": true,
            "lines": [{"day": "2025-06-10", "description": "Kiwi", "amount": -500}],
        }]});
        books.post("bank", new).await.ok();
        assert_ne!(books.apart(2024).await, 0);
        assert_eq!(
            books.get(&closing(2024)).await["accounts"][0]["aside"],
            true
        );
        books.close(2024).await.refused(409, "year_apart");
    })
    .await;
}

#[tokio::test]
async fn what_the_bank_tells_of_a_closed_year_later_is_recorded_once_in_the_next() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        let savings = json!({"number": 1931, "kind": "savings", "name": "Buffer", "opening": 0});
        let savings = books.post("accounts", savings).await.ok().json()["id"].clone();
        books.close(2024).await.ok();
        for (account, amount) in [(json!(books.bank), -900), (savings.clone(), 900)] {
            let line = json!({"day": "2025-06-20", "description": "Sparing", "amount": amount});
            let new = json!({"file": "dnb.csv",
                             "accounts": [{"account": account, "lines": [line]}]});
            books.post("bank", new).await.ok();
        }
        let lines = books.get("bank").await["lines"].clone();
        let lines: Vec<_> = lines.as_array().unwrap().iter().collect();
        let transfer = |line: &Value, day: &str| {
            json!({"id": Uuid::new_v4(), "kind": "transfer", "day": day, "description": "Sparing",
                   "account": books.bank, "to": savings, "amount": 900, "lines": [],
                   "receipts": [], "bankLine": line["id"], "unlessThere": true})
        };
        books
            .post("entries", transfer(lines[0], "2025-06-20"))
            .await
            .refused(422, "year_closed");
        let moved = books.record(transfer(lines[0], "2025-08-01")).await;
        books
            .post("entries", transfer(lines[1], "2025-08-01"))
            .await
            .refused(409, "already_moved");
        let path = format!("{}/bank/{}", books.path, lines[1]["id"].as_str().unwrap());
        let recorded = json!({"entry": moved, "skipped": false});
        app.put(&books.kari, &path, recorded).await.ok();
        // Neither side of it sets the next year apart from the bank.
        let line = json!({"day": "2026-07-31", "description": "Kiwi", "amount": -5});
        let new = json!({"file": "dnb.csv", "accounts": [{
            "account": books.bank, "lines": [line],
            "balance": {"day": "2026-07-31", "amount": 100_000 - 905}}]});
        books.post("bank", new).await.ok();
        assert_eq!(books.apart(2025).await, 0);
    })
    .await;
}

#[tokio::test]
async fn an_entry_and_the_closing_of_its_year_do_not_pass_each_other() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        let entry = with(books.expense(500), "day", json!("2025-07-31"));
        let (recorded, closed, ()) = tokio::join!(
            books.post("entries", entry),
            books.close(2024),
            app.hold("select from organizations for update"),
        );
        closed.ok();
        // Whichever came first.
        let entries = books.get("entries").await.as_array().unwrap().len();
        if recorded.status.is_success() {
            assert_eq!(entries, 1);
        } else {
            recorded.refused(422, "year_closed");
            assert_eq!(entries, 0);
        }
    })
    .await;
}

#[tokio::test]
async fn the_database_keeps_closed_years_too() {
    with_app(async |app| {
        let books = Books::since_2024(app).await;
        books.spend("2025-07-31", 500).await;
        books.close(2024).await.ok();
        for sql in [
            "insert into entries (id, organization_id, number, kind, day, description, created_by)
             select gen_random_uuid(), organization_id, 99, kind, day, 'Sent', created_by
             from entries",
            "update entries set description = 'Is'",
            "update accounts set opening = 5 where kind = 'bank'",
            "delete from accounts where kind = 'bank'",
        ] {
            assert!(sqlx::query(sql).execute(&app.db).await.is_err(), "{sql}");
        }
    })
    .await;
}
