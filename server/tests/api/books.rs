//! Accounts, categories, activities, entries and receipts.

use super::*;

const PDF: &[u8] = b"%PDF-1.7 a receipt";

/// Every route of an organization's accounts, with some id where it takes
/// one.
pub(crate) fn routes(path: &str) -> Vec<(Method, String)> {
    let id = Uuid::new_v4();
    [
        (Method::GET, "books".to_owned()),
        (Method::GET, "entries".to_owned()),
        (Method::GET, "bank".to_owned()),
        (Method::GET, "reports/2026".to_owned()),
        (Method::GET, format!("entries/{id}")),
        (Method::GET, format!("receipts/{id}")),
    ]
    .map(|(method, route)| (method, format!("{path}/{route}")))
    .into_iter()
    .chain(changes(path))
    .collect()
}

/// Those that only the treasurer may use.
fn changes(path: &str) -> Vec<(Method, String)> {
    let id = Uuid::new_v4();
    [
        (Method::PUT, "settings".to_owned()),
        (Method::POST, "accounts".to_owned()),
        (Method::PUT, format!("accounts/{id}")),
        (Method::DELETE, format!("accounts/{id}")),
        (Method::POST, "categories".to_owned()),
        (Method::PUT, format!("categories/{id}")),
        (Method::DELETE, format!("categories/{id}")),
        (Method::POST, "activities".to_owned()),
        (Method::PUT, format!("activities/{id}")),
        (Method::DELETE, format!("activities/{id}")),
        (Method::POST, "entries".to_owned()),
        (Method::POST, format!("entries/{id}/reversal")),
        (Method::POST, format!("entries/{id}/receipts")),
        (Method::PUT, format!("entries/{id}/wording")),
        (Method::POST, "receipts?name=a.pdf".to_owned()),
        (Method::POST, "payments".to_owned()),
        (Method::POST, "bank".to_owned()),
        (Method::PUT, format!("bank/{id}")),
        (Method::DELETE, format!("bank/imports/{id}")),
        (Method::GET, "years/2026/closing".to_owned()),
        (Method::POST, "years/2026/closing".to_owned()),
        (Method::PUT, "years/2026/budget".to_owned()),
    ]
    .map(|(method, route)| (method, format!("{path}/{route}")))
    .to_vec()
}

/// An organization with a treasurer, kari, and something to record with.
pub(crate) struct Books<'a> {
    pub(crate) app: &'a App,
    pub(crate) ada: User,
    pub(crate) kari: User,
    pub(crate) path: String,
    pub(crate) bank: String,
    pub(crate) food: String,
    pub(crate) sales: String,
    pub(crate) fair: String,
}

impl<'a> Books<'a> {
    pub(crate) async fn new(app: &'a App) -> Self {
        let (ada, path) = app.organization().await;
        let kari = app.join(&ada, &path, "kari", TREASURER).await;
        let make = async |what: &str, new: Value| {
            let made = app.post(&kari, &format!("{path}/{what}"), new).await.ok();
            made.json()["id"].as_str().unwrap().to_owned()
        };
        let bank =
            json!({"number": 1920, "kind": "bank", "name": "Brukskonto", "opening": 100_000});
        let (bank, food, sales, fair) = (
            make("accounts", bank).await,
            make(
                "categories",
                json!({"number": 4010, "kind": "expense", "name": "Mat"}),
            )
            .await,
            make(
                "categories",
                json!({"number": 3010, "kind": "income", "name": "Kiosk"}),
            )
            .await,
            make(
                "activities",
                json!({"name": "Høstfest", "day": "2026-10-10"}),
            )
            .await,
        );
        Self {
            app,
            ada,
            kari,
            path,
            bank,
            food,
            sales,
            fair,
        }
    }

    /// Something bought for the event, with nothing to show for it.
    pub(crate) fn expense(&self, amount: i64) -> Value {
        json!({
            "id": Uuid::new_v4(),
            "kind": "expense",
            "day": "2026-10-09",
            "description": "Pølser",
            "party": "Liv",
            "noReceipt": "Borte",
            "account": self.bank,
            "lines": [{"category": self.food, "activity": self.fair, "amount": amount}],
            "receipts": [],
        })
    }

    pub(crate) async fn post(&self, route: &str, body: Value) -> Answer {
        let path = format!("{}/{route}", self.path);
        self.app.post(&self.kari, &path, body).await
    }

    pub(crate) async fn get(&self, route: &str) -> Value {
        let path = format!("{}/{route}", self.path);
        self.app.get(&self.kari, &path).await.ok().json()
    }

    /// Records `entry`, and returns its id.
    pub(crate) async fn record(&self, entry: Value) -> String {
        let made = self.post("entries", entry).await.ok().json();
        made["id"].as_str().unwrap().to_owned()
    }

    pub(crate) async fn upload(&self, name: &str, content: &'static [u8]) -> Answer {
        let request = Request::post(format!("{}/receipts?name={name}", self.path))
            .header(header::COOKIE, &self.kari.0)
            .header(REQUEST_HEADER, "1")
            .body(Body::from(content))
            .unwrap();
        self.app.send(request).await
    }

    pub(crate) async fn receipt(&self) -> String {
        let made = self.upload("kvittering.pdf", PDF).await.ok().json();
        made["id"].as_str().unwrap().to_owned()
    }

    pub(crate) async fn balance(&self) -> i64 {
        self.get("books").await["accounts"][0]["balance"]
            .as_i64()
            .unwrap()
    }
}

/// `entry` with `key` set to `value`.
pub(crate) fn with(mut entry: Value, key: &str, value: Value) -> Value {
    entry[key] = value;
    entry
}

#[tokio::test]
async fn what_comes_in_and_goes_out_is_recorded() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let receipt = books.receipt().await;
        let split = json!([
            {"category": books.food, "activity": books.fair, "amount": 12_050},
            {"category": books.food, "activity": null, "amount": 950},
        ]);
        let expense = with(books.expense(1), "lines", split);
        let expense = with(expense, "receipts", json!([receipt]));
        let paid = books.record(expense).await;
        let income = with(books.expense(1), "kind", json!("income"));
        let income = with(
            income,
            "lines",
            json!([{"category": books.sales, "activity": books.fair, "amount": 50_000}]),
        );
        books.record(with(income, "party", json!(" "))).await;

        let paid = books.get(&format!("entries/{paid}")).await;
        assert_eq!(paid["number"], 1);
        assert_eq!(paid["total"], -13_000);
        assert_eq!(paid["lines"][0]["amount"], -12_050);
        assert_eq!(paid["lines"][1]["activity"], Value::Null);
        assert_eq!(paid["party"], "Liv");
        assert_eq!(paid["recordedBy"], "kari");
        assert_eq!(paid["receipts"][0]["mediaType"], "application/pdf");
        // Of no use beside a receipt.
        assert_eq!(paid["noReceipt"], Value::Null);
        let entries = books.get("entries?year=2026").await;
        assert_eq!(entries[0]["number"], 2);
        assert_eq!(entries[0]["total"], 50_000);
        assert_eq!(entries[0]["party"], Value::Null);
        assert_eq!(books.get("entries?year=2025").await, json!([]));
        assert_eq!(books.balance().await, 137_000);
        let parts = books.get("reports/2026").await["activities"].clone();
        let of_fair = parts.as_array().unwrap().iter();
        let of_fair = of_fair.filter(|part| part["activity"] == json!(books.fair));
        let amounts: Vec<_> = of_fair.map(|part| part["amount"].clone()).collect();
        assert_eq!(amounts, [json!(50_000), json!(-12_050)]);
    })
    .await;
}

#[tokio::test]
async fn an_entry_is_recorded_once_and_numbers_have_no_gaps() {
    with_app(async |app| {
        let books = Books::new(app).await;
        // Sent again, as the answer never came.
        let entry = books.expense(100);
        let (first, second) = tokio::join!(
            books.post("entries", entry.clone()),
            books.post("entries", entry.clone())
        );
        assert_eq!(first.ok().json(), second.ok().json());
        // One that comes to nothing takes no number.
        let unknown = with(books.expense(100), "receipts", json!([Uuid::new_v4()]));
        books
            .post("entries", unknown)
            .await
            .refused(422, "receipt_gone");
        let many = (0..8).map(|_| books.post("entries", books.expense(100)));
        for answer in futures(many).await {
            answer.ok();
        }
        let mut numbers: Vec<i64> = books
            .get("entries")
            .await
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["number"].as_i64().unwrap())
            .collect();
        numbers.sort_unstable();
        assert_eq!(numbers, (1..=9).collect::<Vec<_>>());
        assert_eq!(books.balance().await, 100_000 - 900);
    })
    .await;
}

/// All of `all`, at once.
async fn futures<T>(all: impl Iterator<Item = impl Future<Output = T>>) -> Vec<T> {
    let mut all: Vec<_> = all.map(|one| (Box::pin(one), None)).collect();
    std::future::poll_fn(|context| {
        let mut waiting = false;
        for (one, answer) in &mut all {
            if answer.is_none() {
                match one.as_mut().poll(context) {
                    std::task::Poll::Ready(got) => *answer = Some(got),
                    std::task::Poll::Pending => waiting = true,
                }
            }
        }
        if waiting {
            std::task::Poll::Pending
        } else {
            std::task::Poll::Ready(())
        }
    })
    .await;
    all.into_iter().filter_map(|(_, answer)| answer).collect()
}

#[tokio::test]
async fn a_mistake_is_reversed_and_recorded_anew() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let receipt = books.receipt().await;
        let wrong = with(books.expense(500), "receipts", json!([receipt]));
        let wrong_id = books.record(wrong.clone()).await;
        // A receipt is of one entry, until that is reversed.
        let other = with(books.expense(500), "receipts", json!([receipt]));
        books
            .post("entries", other)
            .await
            .refused(422, "receipt_gone");

        let right = with(books.expense(700), "corrects", json!(wrong_id));
        let right = with(right, "receipts", json!([receipt]));
        let right_id = books.record(right).await;
        assert_eq!(books.balance().await, 100_000 - 700);
        let wrong = books.get(&format!("entries/{wrong_id}")).await;
        assert_eq!(wrong["correctedBy"]["number"], 3);
        assert_eq!(wrong["reversedBy"]["number"], 2);
        assert_eq!(wrong["total"], -500);
        assert_eq!(wrong["receipts"][0]["id"], json!(receipt));
        let reversal = wrong["reversedBy"]["id"].as_str().unwrap();
        let reversal = books.get(&format!("entries/{reversal}")).await;
        assert_eq!(reversal["kind"], "reversal");
        assert_eq!(reversal["total"], 500);
        assert_eq!(reversal["day"], "2026-10-09");
        assert_eq!(reversal["reverses"]["number"], 1);

        // Neither twice, nor of a reversal.
        let undo = || json!({"id": Uuid::new_v4(), "reason": "Ført to ganger"});
        for id in [&json!(wrong_id), &reversal["id"]] {
            let route = format!("entries/{}/reversal", id.as_str().unwrap());
            books
                .post(&route, undo())
                .await
                .refused(409, "already_reversed");
        }
        let again = with(books.expense(1), "corrects", json!(wrong_id));
        books
            .post("entries", again)
            .await
            .refused(409, "already_reversed");
        let route = format!("entries/{right_id}/reversal");
        let no_reason = with(undo(), "reason", json!(" "));
        books.post(&route, no_reason).await.refused(422, "required");
        books.post(&route, undo()).await.ok();
        assert_eq!(books.balance().await, 100_000);
        let report = books.get("reports/2026").await;
        assert_eq!(report["activities"][0]["amount"], 0);
    })
    .await;
}

#[tokio::test]
async fn what_was_changed_before_it_was_sent_again_is_not_taken_for_the_same() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let receipt = books.receipt().await;
        let entry = with(books.expense(200), "receipts", json!([receipt]));
        let id = books.record(entry.clone()).await;
        for (key, value) in [
            (
                "lines",
                json!([{"category": books.food, "activity": books.fair, "amount": 300}]),
            ),
            (
                "lines",
                json!([{"category": books.food, "activity": null, "amount": 200}]),
            ),
            ("day", json!("2026-10-08")),
            ("description", json!("Brød")),
            ("party", Value::Null),
            ("kind", json!("income")),
            ("account", json!(Uuid::new_v4())),
            ("receipts", json!([])),
        ] {
            books
                .post("entries", with(entry.clone(), key, value))
                .await
                .refused(409, "already_recorded");
        }
        // The same is the same, also as a receipt was added meanwhile.
        let more = json!({"receipts": [books.receipt().await]});
        books
            .post(&format!("entries/{id}/receipts"), more)
            .await
            .ok();
        let spaced = with(entry, "description", json!(" Pølser "));
        assert_eq!(books.post("entries", spaced).await.status, 200);

        // Nor is a correction, whose wrong one is reversed by then.
        let wrong = books.record(books.expense(7)).await;
        let right = with(books.expense(7), "corrects", json!(wrong));
        let first = books.post("entries", right.clone()).await.ok().json();
        assert_eq!(
            books.post("entries", right.clone()).await.ok().json(),
            first
        );
        for (key, value) in [("noReceipt", json!("Mistet")), ("corrects", Value::Null)] {
            books
                .post("entries", with(right.clone(), key, value))
                .await
                .refused(409, "already_recorded");
        }

        let route = format!("entries/{id}/reversal");
        let undo = json!({"id": Uuid::new_v4(), "reason": "Feil"});
        let first = books.post(&route, undo.clone()).await.ok().json();
        assert_eq!(books.post(&route, undo.clone()).await.ok().json(), first);
        books
            .post(&route, with(undo.clone(), "reason", json!("Annet")))
            .await
            .refused(409, "already_recorded");
        let other = books.record(books.expense(5)).await;
        books
            .post(&format!("entries/{other}/reversal"), undo)
            .await
            .refused(409, "already_recorded");
        assert_eq!(books.balance().await, 100_000 - 7 - 5);
    })
    .await;
}

#[tokio::test]
async fn receipts_that_come_later_are_added_once() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let entry = books.record(books.expense(100)).await;
        let route = format!("entries/{entry}/receipts");
        let two = [books.receipt().await, books.receipt().await];
        books.post(&route, json!({"receipts": [two[0]]})).await.ok();
        // As the answer never came, and one more was chosen.
        for _ in 0..2 {
            books.post(&route, json!({"receipts": two})).await.ok();
        }
        let shown = books.get(&format!("entries/{entry}")).await;
        let ids: Vec<_> = shown["receipts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|receipt| receipt["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(ids, two);
    })
    .await;
}

#[tokio::test]
async fn a_year_goes_from_august_to_july() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let early = json!({"prefix": "FAU", "begins": "2024-08-01"});
        let path = format!("{}/settings", books.path);
        app.put(&books.kari, &path, early).await.ok();
        for day in ["2025-07-31", "2025-08-01"] {
            books
                .record(with(books.expense(1), "day", json!(day)))
                .await;
        }
        for (year, day) in [(2024, "2025-07-31"), (2025, "2025-08-01")] {
            let entries = books.get(&format!("entries?year={year}")).await;
            assert_eq!(entries.as_array().unwrap().len(), 1);
            assert_eq!(entries[0]["day"], day);
        }
    })
    .await;
}

#[tokio::test]
async fn an_entry_that_makes_no_sense_is_refused() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let other = app.another_organization(&books.ada).await;
        let ada_id = app.id(&books.ada).await;
        app.put(&books.ada, &format!("{other}/members/{ada_id}"), roles([true, true]))
            .await
            .ok();
        let their = async |what: &str, new: Value| {
            let made = app.post(&books.ada, &format!("{other}/{what}"), new).await;
            made.ok().json()["id"].as_str().unwrap().to_owned()
        };
        let account = their(
            "accounts",
            json!({"number": 1920, "kind": "bank", "name": "Deres", "opening": 0}),
        )
        .await;
        let category = their("categories", json!({"number": 4010, "kind": "expense", "name": "Deres"})).await;
        let event = their("activities", json!({"name": "Deres", "day": "2026-10-10"})).await;
        // Nor can they be deleted from here.
        for (what, id) in [
            ("accounts", &account),
            ("categories", &category),
            ("activities", &event),
        ] {
            app.delete(&books.kari, &format!("{}/{what}/{id}", books.path))
                .await
                .refused(404, "not_found");
        }
        let upload = Request::post(format!("{other}/receipts?name=a.pdf"))
            .header(header::COOKIE, &books.ada.0)
            .header(REQUEST_HEADER, "1")
            .body(Body::from(PDF))
            .unwrap();
        let receipt = app.send(upload).await.ok().json()["id"].clone();
        let theirs = json!({
            "id": Uuid::new_v4(),
            "kind": "expense",
            "day": "2026-10-09",
            "description": "Deres",
            "noReceipt": "Borte",
            "account": account,
            "lines": [{"category": category, "activity": event, "amount": 1}],
            "receipts": [],
        });
        let their_entry = their("entries", theirs.clone()).await;
        books
            .post("entries", with(books.expense(1), "corrects", json!(their_entry)))
            .await
            .refused(404, "not_found");
        books.post("entries", theirs).await.refused(404, "not_found");
        let of = |category: &str, amount: i64| json!([{"category": category, "activity": null, "amount": amount}]);
        let good = || books.expense(100);
        for (entry, code) in [
            (with(good(), "description", json!("")), "required"),
            (with(good(), "noReceipt", Value::Null), "required"),
            (with(good(), "day", json!("2026-07-31")), "before_start"),
            (with(good(), "day", json!("2099-01-01")), "in_future"),
            (with(good(), "account", json!(account)), "unknown"),
            (with(good(), "lines", of(&category, 1)), "unknown"),
            (
                with(
                    good(),
                    "lines",
                    json!([{"category": books.food, "activity": event, "amount": 1}]),
                ),
                "unknown",
            ),
            (with(good(), "receipts", json!([receipt])), "receipt_gone"),
            (with(good(), "account", json!(books.food)), "unknown"),
            // Of the other way.
            (with(good(), "lines", of(&books.sales, 100)), "unknown"),
            (with(good(), "lines", of(&books.food, 0)), "not_an_amount"),
            (with(good(), "lines", of(&books.food, -5)), "not_an_amount"),
            (
                with(good(), "lines", of(&books.food, i64::MAX)),
                "not_an_amount",
            ),
            (with(good(), "lines", json!([])), "too_many"),
        ] {
            books.post("entries", entry).await.refused(422, code);
        }
        assert_eq!(books.get("entries").await, json!([]));
        assert_eq!(books.get("books").await["used"], false);
    })
    .await;
}

#[tokio::test]
async fn what_is_recorded_is_kept_for_good() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let receipt = books.receipt().await;
        books
            .record(with(books.expense(100), "receipts", json!([receipt])))
            .await;
        for change in [
            "update entries set day = day - 1",
            "update entries set number = 7, description = 'x'",
            "update entries set no_receipt = 'Borte'",
            "delete from entries",
            "truncate entries cascade",
            "update postings set amount = amount * 2",
            "delete from postings",
            "truncate postings",
            "delete from entry_receipts",
            "update receipts set name = 'x'",
            "delete from receipts",
            // Nor is anything added to it later.
            "insert into postings select entry_id, line + 10, organization_id, account_id,
                                         category_id, event_id, amount from postings",
            // What does not balance is not recorded at all.
            "insert into entries (organization_id, number, kind, day, description, created_by)
             select organization_id, 99, kind, day, description, created_by from entries",
        ] {
            let done = sqlx::query(change).execute(&app.db).await;
            assert!(done.is_err(), "{change}");
        }
        assert_eq!(books.balance().await, 99_900);
    })
    .await;
}

#[tokio::test]
async fn the_wording_changes_and_nothing_else() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let new = with(books.expense(100), "kind", json!("outlay"));
        let outlay = books.record(new.clone()).await;
        let path = |id: &str| format!("{}/entries/{id}/wording", books.path);
        let reword = async |id: &str, wording: [Value; 3]| {
            let [description, party, why] = wording;
            let was = books.get(&format!("entries/{id}")).await;
            let wording = json!({"description": description, "party": party, "noReceipt": why,
                                 "was": was});
            app.put(&books.kari, &path(id), wording).await
        };
        let all = |text: &str| [json!(text), json!("Liv Dahl"), json!("Mistet")];
        let entry = async |id: &str| books.get(&format!("entries/{id}")).await;
        let before = entry(&outlay).await;
        let year = books.get("reports/2026").await;
        assert_eq!(before["rewordings"], json!([]));

        for (wording, code) in [
            ([json!(" "), json!("Liv"), json!("Borte")], "required"),
            ([json!("Brus"), json!(null), json!("Borte")], "required"),
            ([json!("Brus"), json!("Liv"), json!(null)], "required"),
            (all(&"a".repeat(201)), "too_long"),
        ] {
            reword(&outlay, wording).await.refused(422, code);
        }
        reword(&outlay, all(" Brus og\n pølser ")).await.ok();
        // The same again is no change.
        reword(&outlay, all("Brus og pølser")).await.ok();
        reword(&outlay, all("Brus")).await.ok();

        let mut after = entry(&outlay).await;
        let was: Vec<Value> = after["rewordings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|each| json!([each["by"], each["was"]]))
            .collect();
        assert_eq!(
            was,
            [
                json!(["kari", {"description": "Brus og pølser", "party": "Liv Dahl",
                                "noReceipt": "Mistet"}]),
                json!(["kari", {"description": "Pølser", "party": "Liv", "noReceipt": "Borte"}]),
            ]
        );
        assert_eq!(after["description"], "Brus");
        assert_eq!(after["party"], "Liv Dahl");
        assert_eq!(after["noReceipt"], "Mistet");
        for part in ["description", "party", "noReceipt", "rewordings"] {
            after[part] = before[part].clone();
        }
        assert_eq!(after, before);
        assert_eq!(books.get("reports/2026").await, year);
        // Sent again as it was recorded, it is not what is there.
        books
            .post("entries", new)
            .await
            .refused(409, "already_recorded");

        // One with a receipt is not said to have none.
        let shown = with(books.expense(5), "receipts", json!([books.receipt().await]));
        let shown = books.record(with(shown, "noReceipt", Value::Null)).await;
        reword(&shown, [json!("Is"), json!(null), json!("Borte")])
            .await
            .ok();
        let is = entry(&shown).await;
        assert_eq!(
            [&is["description"], &is["party"], &is["noReceipt"]],
            [&json!("Is"), &Value::Null, &Value::Null]
        );

        // Nor is what another has written meanwhile lost, unless it is the same.
        let late = |text: &str| {
            json!({"description": text, "party": null, "noReceipt": null, "was": before})
        };
        app.put(&books.kari, &path(&shown), late("Saft"))
            .await
            .refused(409, "wording_changed");
        app.put(&books.kari, &path(&shown), late("Is")).await.ok();

        // What is reversed stays, as does what reversed it.
        let undo = json!({"id": Uuid::new_v4(), "reason": "Feil"});
        let undone = books
            .post(&format!("entries/{outlay}/reversal"), undo)
            .await;
        let undone = undone.ok().json()["id"].as_str().unwrap().to_owned();
        for id in [&outlay, &undone] {
            reword(id, all("Is")).await.refused(409, "already_reversed");
        }

        // Nor by the treasurer of another organization.
        let other = app.another_organization(&books.ada).await;
        let liv = app.join(&books.ada, &other, "liv", TREASURER).await;
        app.put(
            &liv,
            &format!("{other}/entries/{shown}/wording"),
            json!({"description": "x", "party": null, "noReceipt": null, "was": is}),
        )
        .await
        .refused(404, "not_found");
    })
    .await;
}

#[tokio::test]
async fn a_payment_of_many_can_say_more_than_one_may_write() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let mut outlays = Vec::new();
        for text in ["a", "b"] {
            let long = with(books.expense(5), "description", json!(text.repeat(150)));
            outlays.push(books.record(with(long, "kind", json!("outlay"))).await);
        }
        let pay = json!({"id": Uuid::new_v4(), "day": "2026-10-20", "account": books.bank,
                         "outlays": outlays});
        let paid = books.post("payments", pay).await.ok().json();
        let paid = paid["id"].as_str().unwrap();
        let route = format!("entries/{paid}");
        let was = books.get(&route).await;
        let path = format!("{}/{route}/wording", books.path);
        let reword = async |text: &str| {
            let new = json!({"description": text, "party": "Liv", "noReceipt": null, "was": was});
            app.put(&books.kari, &path, new).await
        };
        let text = "c".repeat(302);
        reword(&text).await.ok();
        assert_eq!(books.get(&route).await["description"], json!(text));
        reword(&"c".repeat(303)).await.refused(422, "too_long");
    })
    .await;
}

#[tokio::test]
async fn a_category_can_be_deleted_until_it_is_used() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let delete = async |id: &str| {
            let path = format!("{}/categories/{id}", books.path);
            app.delete(&books.kari, &path).await
        };
        let used = async || {
            let all = books.get("books").await;
            let all = all["categories"].as_array().unwrap().clone();
            all.into_iter()
                .map(|each| (each["number"].clone(), each["used"].clone()))
                .collect::<Vec<_>>()
        };
        let entry = books.record(books.expense(100)).await;
        assert_eq!(
            used().await,
            [(json!(3010), json!(false)), (json!(4010), json!(true))]
        );
        delete(&books.food).await.refused(409, "item_used");
        // Not as it is reversed either, as both are kept.
        books
            .post(
                &format!("entries/{entry}/reversal"),
                json!({"id": Uuid::new_v4(), "reason": "x"}),
            )
            .await
            .ok();
        delete(&books.food).await.refused(409, "item_used");
        delete(&books.sales).await.ok();
        assert_eq!(used().await, [(json!(4010), json!(true))]);
        delete(&books.sales).await.refused(404, "not_found");
        let told: Value =
            sqlx::query_scalar("select detail from changes where kind = 'category_deleted'")
                .fetch_one(&app.db)
                .await
                .unwrap();
        assert_eq!(told["number"], 3010);
        // Its number is free again, and nothing is recorded with what is gone.
        let new = json!({"number": 3010, "kind": "income", "name": "Kiosk"});
        books.post("categories", new).await.ok();
        let gone = with(
            books.expense(100),
            "lines",
            json!([{"category": books.sales, "activity": null, "amount": 100}]),
        );
        assert_eq!(books.post("entries", gone).await.status, 422);
    })
    .await;
}

#[tokio::test]
async fn an_account_or_activity_can_be_deleted_until_it_is_used() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let delete = async |what: &str, id: &str| {
            let path = format!("{}/{what}/{id}", books.path);
            app.delete(&books.kari, &path).await
        };
        let make = async |what: &str, new: Value| {
            let made = books.post(what, new).await.ok().json();
            made["id"].as_str().unwrap().to_owned()
        };
        let account = async |number: i16| {
            let new =
                json!({"number": number, "kind": "bank", "name": number.to_string(), "opening": 5});
            make("accounts", new).await
        };
        // Whether each is told to be used, by its number.
        let used = async |number: i16| {
            let all = books.get("books").await["accounts"].clone();
            let all = all.as_array().unwrap();
            let found = all.iter().find(|each| each["number"] == number);
            found.map(|each| each["used"] == true)
        };

        let spare = account(1930).await;
        assert_eq!(used(1930).await, Some(false));
        delete("accounts", &spare).await.ok();
        assert_eq!(used(1930).await, None);
        delete("accounts", &spare).await.refused(404, "not_found");
        let told: Value =
            sqlx::query_scalar("select detail from changes where kind = 'account_deleted'")
                .fetch_one(&app.db)
                .await
                .unwrap();
        assert_eq!(
            told,
            json!({"id": spare, "number": 1930, "kind": "bank", "name": "1930",
                   "bankNumber": null, "opening": 5, "closed": false})
        );

        // What is owed is always there.
        let all = books.get("books").await["accounts"].clone();
        let owed = all
            .as_array()
            .unwrap()
            .iter()
            .find(|each| each["kind"] == "owed");
        let owed = owed.unwrap()["id"].as_str().unwrap().to_owned();
        delete("accounts", &owed).await.refused(409, "item_used");

        // One that an outlay is only to be paid from, one with a file from the
        // bank until that is undone, and one with an entry.
        let paying = account(1931).await;
        let outlay = with(books.expense(100), "kind", json!("outlay"));
        books.record(with(outlay, "account", json!(paying))).await;
        let imported = account(1932).await;
        let line = json!({"day": "2026-10-09", "description": "Kiwi", "amount": -75});
        let file = json!({"file": "dnb.csv", "accounts": [{"account": imported, "lines": [line]}]});
        books.post("bank", file).await.ok();
        for (number, id) in [(1931, &paying), (1932, &imported), (1920, &books.bank)] {
            if number == 1920 {
                books.record(books.expense(100)).await;
            }
            assert_eq!(used(number).await, Some(true), "{number}");
            delete("accounts", id).await.refused(409, "item_used");
        }
        let import = books.get("bank").await["imports"][0]["id"].clone();
        let import = import.as_str().unwrap();
        delete("bank/imports", import).await.ok();
        delete("accounts", &imported).await.ok();

        let club = make("activities", json!({"name": "Fredagsklubb", "day": null})).await;
        let activities = async || {
            let all = books.get("books").await["activities"].clone();
            let all = all.as_array().unwrap().clone();
            all.into_iter()
                .map(|each| (each["id"].clone(), each["used"].clone()))
                .collect::<Vec<_>>()
        };
        assert!(activities().await.contains(&(json!(club), json!(false))));
        delete("activities", &club).await.ok();
        delete("activities", &books.fair)
            .await
            .refused(409, "item_used");
        assert_eq!(activities().await, [(json!(books.fair), json!(true))]);
    })
    .await;
}

#[tokio::test]
async fn receipts_are_files_that_browsers_only_show() {
    with_app(async |app| {
        let books = Books::new(app).await;
        books
            .upload("side.pdf", b"<script>alert(1)</script>")
            .await
            .refused(422, "not_a_receipt");
        let receipt = books.upload("p%C3%B8lser%0A.jpg", PDF).await.ok().json();
        assert_eq!(receipt["name"], "pølser .jpg");
        let id = receipt["id"].as_str().unwrap();
        let path = format!("{}/receipts/{id}", books.path);
        let shown = app.get(&books.kari, &path).await.ok();
        assert_eq!(shown.body, PDF);
        // What it is, rather than what its name says.
        assert_eq!(shown.headers[header::CONTENT_TYPE], "application/pdf");
        assert_eq!(shown.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(shown.headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            shown.headers[header::CONTENT_DISPOSITION],
            "inline; filename*=UTF-8''p%C3%B8lser%20.jpg"
        );
        let large = Request::post(format!("{}/receipts?name=a.pdf", books.path))
            .header(header::COOKIE, &books.kari.0)
            .header(REQUEST_HEADER, "1")
            .body(Body::from(vec![0; 20 * 1024 * 1024 + 1]))
            .unwrap();
        app.send(large).await.refused(413, "too_large");

        // One that turns up later, and one that is never used.
        let entry = books.record(books.expense(100)).await;
        let more = json!({"receipts": [id]});
        books
            .post(&format!("entries/{entry}/receipts"), more)
            .await
            .ok();
        let unused = books.receipt().await;
        sqlx::raw_sql(
            "alter table receipts disable trigger receipts_stay;
                       update receipts set uploaded_at = now() - interval '2 days';
                       alter table receipts enable trigger receipts_stay",
        )
        .execute(&app.db)
        .await
        .unwrap();
        clean_up_once(&app.db).await;
        app.get(&books.kari, &path).await.ok();
        app.get(&books.kari, &format!("{}/receipts/{unused}", books.path))
            .await
            .refused(404, "not_found");
        let entry = books.get(&format!("entries/{entry}")).await;
        assert_eq!(entry["receipts"][0]["id"], json!(id));
        assert_eq!(entry["noReceipt"], "Borte");
    })
    .await;
}

#[tokio::test]
async fn only_the_treasurer_records_and_all_can_see() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let entry = books.record(books.expense(100)).await;
        let jonas = app.join(&books.ada, &books.path, "jonas", VIEWER).await;
        // An administrator is not the treasurer.
        for user in [&jonas, &books.ada] {
            for route in ["books", "entries", &format!("entries/{entry}")] {
                app.get(user, &format!("{}/{route}", books.path)).await.ok();
            }
            for (method, route) in changes(&books.path) {
                app.call(user, method, &route, books.expense(100))
                    .await
                    .refused(403, "not_allowed");
            }
        }
    })
    .await;
}

#[tokio::test]
async fn what_entries_are_recorded_with_can_change() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let put = async |route: String, new: Value| {
            let path = format!("{}/{route}", books.path);
            app.put(&books.kari, &path, new).await
        };
        let settings = |prefix: &str, begins: &str| json!({"prefix": prefix, "begins": begins});
        for (wrong, code) in [
            (settings("FAU 1", "2026-08-01"), "not_a_prefix"),
            (settings("", "2026-08-01"), "not_a_prefix"),
            (settings("FAU", "2026-08-02"), "not_first_day"),
        ] {
            put("settings".to_owned(), wrong).await.refused(422, code);
        }
        let new = settings("sol", "2026-08-01");
        put("settings".to_owned(), new.clone()).await.ok();
        assert_eq!(books.get("books").await["prefix"], "SOL");

        let account =
            json!({"number": 1920, "kind": "bank", "name": "Drift", "opening": 5, "closed": true});
        put(format!("accounts/{}", books.bank), account).await.ok();
        let changed = &books.get("books").await["accounts"][0];
        assert_eq!(
            (&changed["name"], &changed["balance"]),
            (&json!("Drift"), &json!(5))
        );
        let negative = json!({"number": 1900, "kind": "cash", "name": "Kasse", "opening": -1});
        books
            .post("accounts", negative)
            .await
            .refused(422, "not_an_amount");
        // Names are told apart, whatever their case, within each kind.
        let same = |kind: &str, number: i16| json!({"number": number, "kind": kind, "name": "mat"});
        books
            .post("categories", same("expense", 4020))
            .await
            .refused(409, "name_taken");
        books.post("categories", same("income", 3020)).await.ok();
        // So are numbers, which are of the kind they begin with.
        for (new, code) in [
            (
                json!({"number": 1920, "kind": "cash", "name": "Kasse", "opening": 0}),
                409,
            ),
            (
                json!({"number": 2000, "kind": "cash", "name": "Kasse", "opening": 0}),
                422,
            ),
            (
                json!({"number": 2910, "kind": "owed", "name": "Gjeld", "opening": 0}),
                422,
            ),
        ] {
            assert_eq!(books.post("accounts", new).await.status, code);
        }
        let wrong = json!({"number": 3500, "name": "Mat", "closed": false});
        put(format!("categories/{}", books.food), wrong)
            .await
            .refused(422, "not_a_number");
        let owed = books.get("books").await["accounts"][1].clone();
        assert_eq!(
            (&owed["kind"], &owed["number"]),
            (&json!("owed"), &json!(2910))
        );
        let path = format!("accounts/{}", owed["id"].as_str().unwrap());
        let bank = json!({"number": 1930, "kind": "bank", "name": "Gjeld", "opening": 0});
        put(path.clone(), bank).await.refused(404, "not_found");
        let renamed = json!({"number": 2920, "kind": "owed", "name": "Gjeld", "opening": 9});
        put(path, renamed).await.ok();
        assert_eq!(books.get("books").await["accounts"][1]["balance"], 0);
        // An activity need not be of a day, and has one name even so.
        let club = json!({"name": "Fredagsklubb", "day": null});
        books.post("activities", club.clone()).await.ok();
        books
            .post("activities", club)
            .await
            .refused(409, "name_taken");
        // One of the same name is another only on another day.
        let again = |day: &str| json!({"name": "høstfest", "day": day});
        books
            .post("activities", again("2026-10-10"))
            .await
            .refused(409, "name_taken");
        books.post("activities", again("2027-10-10")).await.ok();
        let category = json!({"number": 4010, "name": "Mat og drikke", "closed": false});
        put(format!("categories/{}", books.food), category)
            .await
            .ok();
        let taken = again("2027-10-10");
        put(format!("activities/{}", books.fair), taken)
            .await
            .refused(409, "name_taken");
        let event = json!({"name": "Vinterfest", "day": "2027-01-10"});
        put(format!("activities/{}", books.fair), event.clone())
            .await
            .ok();
        put(format!("activities/{}", Uuid::new_v4()), event)
            .await
            .refused(404, "not_found");

        // The ID of what is recorded is in the bank.
        books.record(books.expense(100)).await;
        put("settings".to_owned(), new).await.refused(409, "in_use");
    })
    .await;
}
