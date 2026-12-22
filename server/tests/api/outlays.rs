//! Outlays, what pays them, transfers, and what a year came to.

use super::{
    books::{Books, with},
    *,
};

impl Books<'_> {
    /// What Liv paid for the event, to be paid back.
    fn outlay(&self, amount: i64) -> Value {
        with(self.expense(amount), "kind", json!("outlay"))
    }

    fn payment(&self, outlays: &[&String]) -> Value {
        json!({
            "id": Uuid::new_v4(),
            "day": "2026-10-20",
            "account": self.bank,
            "outlays": outlays,
        })
    }

    async fn pay(&self, outlays: &[&String]) -> String {
        let paid = self.post("payments", self.payment(outlays)).await.ok();
        paid.json()["id"].as_str().unwrap().to_owned()
    }

    async fn entry(&self, id: &str) -> Value {
        self.get(&format!("entries/{id}")).await
    }

    /// What is owed, and how many outlays are to be paid.
    async fn owed(&self) -> (i64, i64) {
        let books = self.get("books").await;
        let accounts = books["accounts"].as_array().unwrap();
        let owed = accounts.iter().find(|each| each["kind"] == "owed").unwrap();
        (
            owed["balance"].as_i64().unwrap(),
            books["unpaid"].as_i64().unwrap(),
        )
    }

    async fn vipps(&self) -> String {
        let new = json!({"number": 1970, "kind": "vipps", "name": "Vipps", "opening": 0});
        let made = self.post("accounts", new).await.ok().json();
        made["id"].as_str().unwrap().to_owned()
    }
}

#[tokio::test]
async fn an_outlay_is_owed_until_it_is_paid() {
    with_app(async |app| {
        let books = Books::new(app).await;
        books
            .post("entries", with(books.outlay(1), "party", Value::Null))
            .await
            .refused(422, "required");
        let first = books.record(books.outlay(200)).await;
        let second = books.record(books.outlay(300)).await;
        let third = books.record(books.outlay(50)).await;
        assert_eq!(books.balance().await, 100_000);
        assert_eq!(books.owed().await, (-550, 3));
        let shown = books.entry(&first).await;
        assert_eq!(shown["account"], Value::Null);
        assert_eq!(shown["payFrom"], json!(books.bank));
        assert_eq!(shown["total"], -200);
        assert_eq!(shown["paidBy"], Value::Null);

        let payment = books.payment(&[&second, &first]);
        let paid = books.post("payments", payment.clone()).await.ok().json();
        assert_eq!(books.balance().await, 99_500);
        assert_eq!(books.owed().await, (-50, 1));
        assert_eq!(books.entry(&third).await["paidBy"], Value::Null);
        assert_eq!(books.entry(&first).await["paidBy"]["id"], paid["id"]);
        let shown = books.entry(paid["id"].as_str().unwrap()).await;
        assert_eq!(shown["settles"].as_array().unwrap().len(), 2);
        assert_eq!(
            (&shown["total"], &shown["party"]),
            (&json!(-500), &json!("Liv"))
        );
        assert_eq!(shown["lines"], json!([]));

        // Sent again, it is the same; changed, it is not.
        assert_eq!(books.post("payments", payment.clone()).await.status, 200);
        books
            .post("payments", with(payment, "outlays", json!([first])))
            .await
            .refused(409, "already_recorded");
        books
            .post("payments", books.payment(&[&first, &third]))
            .await
            .refused(409, "is_paid");
        books
            .post("payments", books.payment(&[]))
            .await
            .refused(422, "required");
        let expense = books.record(books.expense(10)).await;
        books
            .post("payments", books.payment(&[&expense]))
            .await
            .refused(404, "not_found");
    })
    .await;
}

#[tokio::test]
async fn what_is_paid_stays_paid_as_it_is_corrected() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let outlay = books.record(books.outlay(200)).await;
        let payment = books.pay(&[&outlay]).await;
        let undo = |reason: &str| json!({"id": Uuid::new_v4(), "reason": reason});
        books
            .post(&format!("entries/{outlay}/reversal"), undo("Feil"))
            .await
            .refused(409, "is_paid");
        let correct = |new: Value| with(new, "corrects", json!(outlay));
        for wrong in [books.outlay(300), books.expense(200)] {
            books
                .post("entries", correct(wrong))
                .await
                .refused(409, "is_paid");
        }
        assert_eq!(books.entry(&outlay).await["paidBy"]["id"], json!(payment));

        // Nor was it paid before it was bought.
        let late = with(books.outlay(200), "day", json!("2026-10-21"));
        books
            .post("entries", correct(late.clone()))
            .await
            .refused(422, "paid_before");
        let late = books.record(late).await;
        books
            .post("payments", books.payment(&[&late]))
            .await
            .refused(422, "paid_before");
        books
            .post(&format!("entries/{late}/reversal"), undo("Prøve"))
            .await
            .ok();
        books
            .post("payments", books.payment(&[&late]))
            .await
            .refused(409, "already_reversed");

        let right = with(books.outlay(200), "description", json!("Brød"));
        let right = books.record(correct(right)).await;
        assert_eq!(books.entry(&right).await["paidBy"]["id"], json!(payment));
        assert_eq!(books.entry(&outlay).await["paidBy"], Value::Null);
        assert_eq!(books.owed().await, (0, 0));

        // As the payment is reversed, it is to be paid again.
        let wrong = with(books.expense(200), "corrects", json!(payment));
        books
            .post("entries", wrong)
            .await
            .refused(409, "is_payment");
        books
            .post(&format!("entries/{payment}/reversal"), undo("Feil konto"))
            .await
            .ok();
        assert_eq!(books.owed().await, (-200, 1));
        assert_eq!(books.balance().await, 100_000);
        books.pay(&[&right]).await;
        assert_eq!(books.owed().await, (0, 0));
    })
    .await;
}

#[tokio::test]
async fn money_is_moved_with_what_it_costs() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let vipps = books.vipps().await;
        let sale = with(books.expense(1000), "kind", json!("income"));
        let sale = with(sale, "account", json!(vipps));
        let line = json!([{"category": books.sales, "activity": books.fair, "amount": 1000}]);
        books.record(with(sale, "lines", line)).await;
        let payout = json!({
            "id": Uuid::new_v4(),
            "kind": "transfer",
            "day": "2026-10-12",
            "description": "Fra Vipps",
            "account": vipps,
            "to": books.bank,
            "amount": 980,
            "lines": [{"category": books.food, "activity": books.fair, "amount": 20}],
            "receipts": [],
        });
        let id = books.record(payout.clone()).await;
        assert_eq!(books.post("entries", payout.clone()).await.status, 200);
        assert_eq!(books.balance().await, 100_980);
        let accounts = books.get("books").await["accounts"].clone();
        assert_eq!(accounts[1]["balance"], 0);
        let shown = books.entry(&id).await;
        assert_eq!(
            (&shown["account"], &shown["to"], &shown["total"]),
            (&json!(vipps), &json!(books.bank), &json!(980))
        );
        for (key, value, code) in [
            ("to", json!(vipps), "same_account"),
            ("to", Value::Null, "required"),
            ("to", accounts[2]["id"].clone(), "unknown"),
            ("amount", json!(0), "not_an_amount"),
            ("kind", json!("expense"), "not_a_transfer"),
        ] {
            let wrong = with(payout.clone(), "id", json!(Uuid::new_v4()));
            let wrong = with(with(wrong, "noReceipt", json!("Borte")), key, value);
            books.post("entries", wrong).await.refused(422, code);
        }
        let free = with(
            with(payout, "id", json!(Uuid::new_v4())),
            "lines",
            json!([]),
        );
        books.record(free).await;
    })
    .await;
}

#[tokio::test]
async fn a_year_is_told_of_by_category_account_and_activity() {
    with_app(async |app| {
        let books = Books::new(app).await;
        let early = json!({"prefix": "FAU", "begins": "2025-08-01"});
        let path = format!("{}/settings", books.path);
        app.put(&books.kari, &path, early).await.ok();
        // Bought in the summer, and paid in the next year.
        let june = with(books.outlay(700), "day", json!("2026-06-20"));
        let june = books.record(june).await;
        books.pay(&[&june]).await;
        books.record(books.outlay(200)).await;
        let sale = with(books.expense(900), "kind", json!("income"));
        let line = json!([{"category": books.sales, "activity": null, "amount": 900}]);
        books.record(with(sale, "lines", line)).await;

        let report = books.get("reports/2026").await;
        assert_eq!(
            (&report["from"], &report["to"]),
            (&json!("2026-08-01"), &json!("2027-07-31"))
        );
        assert_eq!(
            report["categories"],
            json!([
                {"category": books.sales, "amount": 900, "before": 0},
                {"category": books.food, "amount": -200, "before": -700},
            ])
        );
        let accounts = report["accounts"].as_array().unwrap();
        let of = |index: usize| {
            let account = &accounts[index];
            (
                account["opening"].as_i64().unwrap(),
                account["closing"].as_i64().unwrap(),
            )
        };
        assert_eq!((of(0), of(1)), ((100_000, 100_200), (-700, -200)));
        assert_eq!(
            report["activities"],
            json!([
                {"activity": null, "category": books.sales, "amount": 900},
                {"activity": books.fair, "category": books.food, "amount": -200},
            ])
        );
        app.get(&books.kari, &format!("{}/reports/1", books.path))
            .await
            .refused(404, "not_found");
    })
    .await;
}
