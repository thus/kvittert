//! Transactions from the bank, and what records them.

use super::{
    books::{Books, with},
    *,
};

impl Books<'_> {
    /// Uploads `lines` of day, text and amount.
    async fn import(&self, lines: &[(&str, &str, i64)]) -> Answer {
        let lines: Vec<Value> = lines
            .iter()
            .map(|(day, text, amount)| json!({"day": day, "description": text, "amount": amount}))
            .collect();
        let new = json!({"file": "dnb.csv", "accounts": [{"account": self.bank, "lines": lines}]});
        self.post("bank", new).await
    }

    /// The id and entry of each line, in the order they are told.
    async fn lines(&self) -> Vec<(String, Value)> {
        let bank = self.get("bank").await;
        let lines = bank["lines"].as_array().unwrap().iter();
        lines
            .map(|line| {
                (
                    line["id"].as_str().unwrap().to_owned(),
                    line["entry"]["id"].clone(),
                )
            })
            .collect()
    }

    async fn change_line(&self, id: &str, entry: &Value, skipped: bool) -> Answer {
        let path = format!("{}/bank/{id}", self.path);
        let new = json!({"entry": entry, "skipped": skipped});
        self.app.put(&self.kari, &path, new).await
    }
}

#[tokio::test]
async fn files_that_overlap_add_each_transaction_once() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let bus = ("2026-10-02", "Buss", -40);
        let sale = ("2026-10-01", "Vipps", 900);
        let added = |answer: Answer| {
            let told = answer.ok().json();
            ["added", "known", "early", "later"].map(|key| told[key].as_i64().unwrap())
        };
        // Two that are alike are two.
        let first = books
            .import(&[
                bus,
                bus,
                sale,
                ("2026-07-31", "Før", 5),
                ("2090-10-01", "Senere", 5),
            ])
            .await;
        assert_eq!(added(first), [3, 0, 1, 1]);
        assert_eq!(added(books.import(&[bus, bus, sale]).await), [0, 3, 0, 0]);
        // Also as a third turns up, and however they are spaced.
        let more = [
            bus,
            ("2026-10-02", " Buss ", -40),
            bus,
            ("2026-10-03", "Buss", -40),
        ];
        assert_eq!(added(books.import(&more).await), [2, 2, 0, 0]);
        assert_eq!(books.get("books").await["unrecorded"], 5);
        for (wrong, code) in [
            (("2026-10-01", "Null", 0), "not_an_amount"),
            (("2026-10-01", " ", 5), "required"),
        ] {
            books.import(&[bus, wrong]).await.refused(422, code);
        }

        // They were taken from the first day on, which stays.
        let told = books.get("books").await;
        assert_eq!(
            (&told["used"], &told["settled"]),
            (&json!(false), &json!(true))
        );
        let settings = json!({"prefix": "FAU", "begins": "2026-09-01"});
        let path = format!("{}/settings", books.path);
        app.put(&books.kari, &path, settings)
            .await
            .refused(409, "in_use");

        // A file is taken back with its lines, unless one is recorded.
        let imports = books.get("bank").await["imports"].clone();
        assert_eq!(
            (&imports[0]["lines"], &imports[1]["lines"]),
            (&json!(2), &json!(3))
        );
        let undo = async |import: &Value| {
            let id = import["id"].as_str().unwrap();
            let path = format!("{}/bank/imports/{id}", books.path);
            app.call(&books.kari, Method::DELETE, &path, Value::Null)
                .await
        };
        undo(&imports[0]).await.ok();
        assert_eq!(books.lines().await.len(), 3);
        let entry = json!(books.record(books.expense(40)).await);
        let line = books.lines().await[0].0.clone();
        books.change_line(&line, &entry, false).await.ok();
        undo(&imports[1]).await.refused(409, "lines_recorded");
    })
    .await;
}

#[tokio::test]
async fn a_transaction_is_recorded_by_what_is_as_much() {
    with_app(async |app| {
        let books = Books::new(app).await;
        books
            .import(&[
                ("2026-10-20", "FAU-1", -200),
                ("2026-10-09", "Kiwi", -75),
                ("2026-10-08", "Renter", 3),
            ])
            .await
            .ok();
        let [paid, bought, interest] = &books.lines().await[..] else {
            panic!("three lines")
        };
        let outlay = with(books.expense(200), "kind", json!("outlay"));
        let outlay = books.record(outlay).await;
        let payment = json!({
            "id": Uuid::new_v4(),
            "day": "2026-10-20",
            "account": books.bank,
            "outlays": [outlay],
            "bankLine": paid.0,
        });
        let payment = books.post("payments", payment).await.ok().json()["id"].clone();
        // What is of another amount is refused, with all that was to be recorded.
        let wrong = with(books.expense(76), "bankLine", json!(bought.0));
        books
            .post("entries", wrong)
            .await
            .refused(422, "not_as_bank");
        let right = with(books.expense(75), "bankLine", json!(bought.0));
        let right = books.record(right).await;
        assert_eq!(books.entry_lines(&right).await, 1);
        let other = with(books.expense(75), "bankLine", json!(bought.0));
        books
            .post("entries", other)
            .await
            .refused(409, "already_linked");
        books
            .change_line(&interest.0, &Value::Null, true)
            .await
            .ok();
        assert_eq!(books.get("books").await["unrecorded"], 0);
        let entries = |lines: Vec<(String, Value)>| lines.into_iter().map(|line| line.1);
        assert!(entries(books.lines().await).eq([payment.clone(), json!(right), Value::Null]));

        // A correction of as much is what records it now; else nothing does.
        let correct = |new: Value, wrong: &str| with(new, "corrects", json!(wrong));
        let same = books.record(correct(books.expense(75), &right)).await;
        assert_eq!(books.lines().await[1].1, json!(same));
        books.record(correct(books.expense(80), &same)).await;
        assert_eq!(books.lines().await[1].1, Value::Null);
        let undo = json!({"id": Uuid::new_v4(), "reason": "Feil"});
        let payment = payment.as_str().unwrap();
        books
            .post(&format!("entries/{payment}/reversal"), undo)
            .await
            .ok();
        assert_eq!(books.lines().await[0].1, Value::Null);
        assert_eq!(books.get("books").await["unrecorded"], 2);
        // Nothing records what is undone.
        books
            .change_line(&paid.0, &json!(payment), false)
            .await
            .refused(422, "not_as_bank");
    })
    .await;
}

impl Books<'_> {
    /// How many transactions an entry records.
    async fn entry_lines(&self, entry: &str) -> usize {
        let entry = self.get(&format!("entries/{entry}")).await;
        entry["bankLines"].as_array().unwrap().len()
    }
}

#[tokio::test]
async fn nothing_is_of_another_organization() {
    with_app(async |app| {
        let books = Books::new(app).await;
        books.import(&[("2026-10-09", "Kiwi", -75)]).await.ok();
        let line = books.lines().await[0].0.clone();
        let other: String = sqlx::query_scalar(
            "insert into organizations (name) values ('En annen') returning id::text",
        )
        .fetch_one(&app.db)
        .await
        .unwrap();
        let unknown = json!(Uuid::new_v4());
        books
            .change_line(&line, &unknown, false)
            .await
            .refused(422, "not_as_bank");
        books
            .change_line(&Uuid::new_v4().to_string(), &Value::Null, true)
            .await
            .refused(404, "not_found");
        let theirs: String = sqlx::query_scalar(
            "insert into accounts (organization_id, kind, name, opening, number)
             values ($1::uuid, 'bank', 'Deres', 0, 1920) returning id::text",
        )
        .bind(&other)
        .fetch_one(&app.db)
        .await
        .unwrap();
        let line = json!({"day": "2026-10-09", "description": "Kiwi", "amount": -75});
        books
            .post(
                "bank",
                json!({"file": "a.csv", "accounts": [{"account": theirs, "lines": [line]}]}),
            )
            .await
            .refused(422, "unknown");
    })
    .await;
}

#[tokio::test]
async fn a_file_tells_the_number_and_balance_of_its_account() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let send = async |account: &str, number: &str, balance: Value| {
            let line = json!({"day": "2026-10-09", "description": "Kiwi", "amount": -75});
            let new = json!({"file": "dnb.csv", "accounts": [{"account": account, "number": number,
                             "balance": balance, "lines": [line]}]});
            books.post("bank", new).await
        };
        let balance = |day: &str, amount: i64| json!({"day": day, "amount": amount});
        send(&books.bank, "1234.56.78901", Value::Null)
            .await
            .refused(422, "not_a_bank_number");
        let told = send(&books.bank, "1234.56.78903", balance("2026-10-09", 900)).await;
        assert_eq!(told.ok().json()["added"], 1);
        assert_eq!(
            books.get("books").await["accounts"][0]["bankNumber"],
            "12345678903"
        );

        // It is then of no other account, and the account of no other file.
        let savings = json!({"number": 1931, "kind": "savings", "name": "Buffer", "opening": 0});
        let savings = books.post("accounts", savings).await.ok().json();
        let savings = savings["id"].as_str().unwrap();
        for (account, number) in [(savings, "12345678903"), (&*books.bank, "12345678911")] {
            send(account, number, Value::Null)
                .await
                .refused(422, "other_account");
        }
        let taken = json!({"number": 1932, "kind": "bank", "name": "To", "opening": 0,
                           "bankNumber": "1234 56 78903"});
        books
            .post("accounts", taken)
            .await
            .refused(409, "bank_number_taken");

        // The same again adds nothing, nor is a balance to come kept.
        let imports = async || books.get("bank").await["imports"].clone();
        for day in ["2026-10-09", "2090-10-09"] {
            send(&books.bank, "12345678903", balance(day, 900))
                .await
                .ok();
        }
        assert_eq!(imports().await.as_array().unwrap().len(), 1);
        // A new one is, also without any new lines.
        send(&books.bank, "12345678903", balance("2026-10-10", 925))
            .await
            .ok();
        let told = imports().await;
        assert_eq!(told[0]["balance"], balance("2026-10-10", 925));
        assert_eq!(told[0]["lines"], 0);
        assert_eq!(told[1]["balance"], balance("2026-10-09", 900));
        // An older file of a day that is known does not take its place.
        send(&books.bank, "12345678903", balance("2026-10-10", 950))
            .await
            .ok();
        assert_eq!(imports().await.as_array().unwrap().len(), 2);

        // What a file of another account said goes with it.
        let first = told[1]["id"].as_str().unwrap();
        let path = format!("{}/bank/imports/{first}", books.path);
        app.call(&books.kari, Method::DELETE, &path, Value::Null)
            .await
            .ok();
        send(savings, "12345678903", Value::Null).await.ok();
    })
    .await;
}

#[tokio::test]
async fn a_file_of_several_accounts_is_added_in_whole_or_not_at_all() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let club = json!({"number": 1931, "kind": "bank", "name": "Klubb", "opening": 0});
        let club = books.post("accounts", club).await.ok().json();
        let club = club["id"].as_str().unwrap();
        let send = async |numbers: [&str; 2], accounts: [&str; 2], balance: Value| {
            let part = |at: usize, amount: i64| {
                let line = json!({"day": "2026-10-09", "description": "Kiwi", "amount": amount});
                json!({"account": accounts[at], "number": numbers[at], "lines": [line],
                       "balance": balance, "written": true})
            };
            let new = json!({"file": "dnb.csv", "accounts": [part(0, -75), part(1, 900)]});
            books.post("bank", new).await
        };
        let bank = &*books.bank;
        let numbers = ["12345678903", "12345678911"];
        // The other one is refused, so none is added, nor any number kept.
        send(["12345678903", "12345678903"], [bank, club], Value::Null)
            .await
            .refused(422, "other_account");
        send(numbers, [bank, bank], Value::Null)
            .await
            .refused(422, "other_account");
        assert_eq!(books.get("bank").await["lines"], json!([]));
        assert_eq!(
            books.get("books").await["accounts"][0]["bankNumber"],
            Value::Null
        );
        let empty = json!({"file": "dnb.csv", "accounts": []});
        books
            .post("bank", empty)
            .await
            .refused(422, "too_many_lines");

        let told = send(numbers, [bank, club], Value::Null).await.ok().json();
        assert_eq!((&told["added"], &told["known"]), (&json!(2), &json!(0)));
        let there = books.get("bank").await;
        let amount_on = |account: &str| {
            let lines = there["lines"].as_array().unwrap();
            let found = lines.iter().find(|line| line["account"] == account);
            found.unwrap()["amount"].clone()
        };
        assert_eq!((amount_on(bank), amount_on(club)), (json!(-75), json!(900)));
        let known = books.get("books").await["accounts"].clone();
        assert_eq!(known[0]["bankNumber"], numbers[0]);
        assert_eq!(known[1]["bankNumber"], numbers[1]);

        // A balance that someone wrote wrong is written anew, also with
        // nothing else that is new.
        for amount in [800, 900, 900] {
            let balance = json!({"day": "2026-10-09", "amount": amount});
            let told = send(numbers, [bank, club], balance.clone()).await;
            assert_eq!(told.ok().json()["known"], 2);
            let imports = books.get("bank").await["imports"].clone();
            assert_eq!(imports[0]["balance"], balance);
        }
        // One for each account the first time, and for each balance.
        let imports = books.get("bank").await["imports"].clone();
        assert_eq!(imports.as_array().unwrap().len(), 6);
    })
    .await;
}

#[tokio::test]
async fn a_transfer_is_confirmed_once_for_both_accounts() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let savings = json!({"number": 1931, "kind": "savings", "name": "Buffer", "opening": 900});
        let savings = books.post("accounts", savings).await.ok().json();
        let savings = savings["id"].as_str().unwrap();
        let mut lines = Vec::new();
        for (account, day, amount) in [
            (&*books.bank, "2026-10-09", 500),
            (savings, "2026-10-08", -500),
            (&*books.bank, "2026-10-11", 500),
        ] {
            let line = json!({"day": day, "description": "Flyttet", "amount": amount});
            let new =
                json!({"file": "dnb.csv", "accounts": [{"account": account, "lines": [line]}]});
            books.post("bank", new).await.ok();
            let known = books.lines().await;
            let new = known.into_iter().find(|(id, _)| !lines.contains(id));
            lines.push(new.unwrap().0);
        }
        let confirm = async |line: &str, unless_there: bool| {
            let new = json!({
                "id": Uuid::new_v4(), "kind": "transfer", "day": "2026-10-09",
                "description": "Overføring", "account": savings, "to": books.bank, "amount": 500,
                "lines": [], "receipts": [], "bankLine": line, "unlessThere": unless_there,
            });
            books.post("entries", new).await
        };
        confirm(&lines[0], true).await.ok();
        confirm(&lines[1], true).await.refused(409, "already_moved");
        // Another one that the first account tells of is another.
        confirm(&lines[2], true).await.ok();
        // So is one that is written by hand.
        confirm(&lines[1], false).await.ok();
    })
    .await;
}
