//! The API against a real PostgreSQL: that of compose.test.yaml, or the one
//! `KVITTERT_TEST_DATABASE_URL` names. Each test has a database of its own,
//! and people sign in at a fake provider.

mod bank;
mod books;
mod budget;
mod migrations;
mod outlays;
mod years;

use std::{collections::HashMap, env, time::Duration};

use axum::{
    Form, Json, Router,
    body::{Body, Bytes},
    http::{HeaderMap, Method, Request, StatusCode, header},
    routing::{get, post},
};
use http_body_util::BodyExt;
use kvittert::{
    AppState, MIGRATOR, REQUEST_HEADER, clean_up_once, config::Config, db, forget_operators,
    invite_administrator, router,
};
use serde_json::{Value, json};
use sign_in::config::{GithubConfig, OidcConfig, OidcKind, Providers, Secret};
use sqlx::{AssertSqlSafe, ConnectOptions, Connection, PgPool, postgres::PgConnectOptions};
use tower::ServiceExt;
use uuid::Uuid;

struct App {
    router: Router,
    db: PgPool,
}

/// Someone signed in, by their cookie.
struct User(String);

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|_| panic!("{}: not JSON: {:?}", self.status, self.body))
    }

    /// Asserts a refusal, by its status and code.
    #[track_caller]
    fn refused(&self, status: u16, code: &str) {
        assert_eq!(
            (self.status.as_u16(), self.json()["code"].as_str()),
            (status, Some(code))
        );
    }

    #[track_caller]
    fn ok(self) -> Self {
        assert!(self.status.is_success(), "{} {:?}", self.status, self.body);
        self
    }

    fn location(&self) -> &str {
        self.headers[header::LOCATION].to_str().unwrap()
    }
}

/// Runs `test` with the application on a new database, dropped after it
/// unless the test fails. Ada is the one who may make organizations.
async fn with_app(test: impl AsyncFnOnce(&App)) {
    with_config(|_| {}, test).await;
}

/// As `with_app`, with what `configure` changes.
async fn with_config(configure: impl FnOnce(&mut Config), test: impl AsyncFnOnce(&App)) {
    let url = env::var("KVITTERT_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://kvittert:kvittert@127.0.0.1:5504/postgres".to_owned());
    let options: PgConnectOptions = url.parse().unwrap();
    let mut admin = options
        .connect()
        .await
        .expect("no test database: docker compose -f compose.test.yaml up -d --wait postgres");
    let name = format!("kvittert_test_{}", Uuid::new_v4().simple());
    sqlx::raw_sql(AssertSqlSafe(format!("create database {name}")))
        .execute(&mut admin)
        .await
        .unwrap();
    let db = PgPool::connect_with(options.database(&name)).await.unwrap();
    MIGRATOR.run(&db).await.unwrap();

    let mut config = Config {
        listen: ([127, 0, 0, 1], 0).into(),
        public_url: "http://kvittert.test".parse().unwrap(),
        database_url: Secret(String::new()),
        database_max_connections: 10,
        ui_dir: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/ui").into(),
        session_lifetime: Duration::from_secs(60),
        providers: Providers {
            oidc: Some(OidcConfig {
                internal_url: None,
                issuer: provider().await,
                client_id: "kvittert".to_owned(),
                client_secret: Secret("secret".to_owned()),
                scopes: vec!["openid".to_owned()],
                groups_claim: None,
                name: None,
                kind: OidcKind::Organization,
            }),
            ..Providers::default()
        },
        operator_emails: vec!["ada@kvittert.test".to_owned()],
    };
    configure(&mut config);
    let app = App {
        router: router(AppState::new(db.clone(), config).unwrap()),
        db,
    };
    test(&app).await;
    app.db.close().await;
    sqlx::raw_sql(AssertSqlSafe(format!("drop database {name} with (force)")))
        .execute(&mut admin)
        .await
        .unwrap();
    admin.close().await.unwrap();
}

/// A provider that signs in who a code names, as "nonce:kari", with a
/// verified email of kvittert.test.
async fn provider() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    let metadata = json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/auth"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/keys"),
        "end_session_endpoint": format!("{issuer}/logout"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["HS256"],
    });
    let of_token = issuer.clone();
    let token = async move |Form(form): Form<HashMap<String, String>>| {
        let (nonce, name) = form["code"].split_once(':').unwrap();
        let id_token = id_token(&of_token, name, nonce);
        Json(json!({"access_token": "a", "token_type": "bearer", "id_token": id_token}))
    };
    let provider = Router::new()
        .route(
            "/.well-known/openid-configuration",
            get(async move || Json(metadata)),
        )
        .route("/keys", get(async || Json(json!({"keys": []}))))
        .route("/token", post(token));
    tokio::spawn(async move { axum::serve(listener, provider).await });
    issuer
}

fn id_token(issuer: &str, name: &str, nonce: &str) -> String {
    use openidconnect::{
        Audience, EmptyAdditionalClaims, EndUserEmail, EndUserName, IssuerUrl, LocalizedClaim,
        Nonce, StandardClaims, SubjectIdentifier,
        core::{CoreHmacKey, CoreIdToken, CoreIdTokenClaims, CoreJwsSigningAlgorithm},
    };
    let mut names = LocalizedClaim::new();
    names.insert(None, EndUserName::new(name.to_owned()));
    let now = std::time::SystemTime::now();
    let claims = CoreIdTokenClaims::new(
        IssuerUrl::new(issuer.to_owned()).unwrap(),
        vec![Audience::new("kvittert".to_owned())],
        (now + Duration::from_secs(60)).into(),
        now.into(),
        StandardClaims::new(SubjectIdentifier::new(name.to_owned()))
            .set_name(Some(names))
            .set_email(Some(EndUserEmail::new(format!("{name}@kvittert.test"))))
            .set_email_verified(Some(true)),
        EmptyAdditionalClaims {},
    )
    .set_nonce(Some(Nonce::new(nonce.to_owned())));
    let algorithm = CoreJwsSigningAlgorithm::HmacSha256;
    CoreIdToken::new(claims, &CoreHmacKey::new("secret"), algorithm, None, None)
        .unwrap()
        .to_string()
}

impl App {
    /// Signs in as `name`, asking for `query`. Returns where that leads, and
    /// who that is, if they are let in.
    async fn sign_in_by(&self, name: &str, query: &str) -> (String, Option<User>) {
        let (callback, cookie) = self.start(name, query).await;
        self.come_back(&callback, &cookie).await
    }

    /// Starts a sign-in as `name`. Returns the address the provider sends
    /// the browser back to, and the sign-in's cookie.
    async fn start(&self, name: &str, query: &str) -> (String, String) {
        let answer = self.look(&format!("/auth/login?{query}")).await;
        assert_eq!(answer.status, 303);
        let url: url::Url = answer.location().parse().unwrap();
        let param: HashMap<_, _> = url.query_pairs().into_owned().collect();
        let cookie = answer.headers[header::SET_COOKIE].to_str().unwrap();
        let (nonce, state) = (&param["nonce"], &param["state"]);
        (
            format!("/auth/callback?code={nonce}:{name}&state={state}"),
            cookie.split(';').next().unwrap().to_owned(),
        )
    }

    async fn come_back(&self, callback: &str, cookie: &str) -> (String, Option<User>) {
        let request = Request::get(callback)
            .header(header::COOKIE, cookie)
            .header(header::ACCEPT_LANGUAGE, "en-GB,nb;q=0.5");
        let answer = self.send(request.body(Body::empty()).unwrap()).await;
        let session = answer
            .headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|cookie| cookie.to_str().unwrap().split(';').next())
            .find(|cookie| cookie.starts_with("kvittert_session="))
            .map(|cookie| User(cookie.to_owned()));
        (answer.location().to_owned(), session)
    }

    async fn sign_in(&self, name: &str) -> User {
        let (location, user) = self.sign_in_by(name, "").await;
        user.unwrap_or_else(|| panic!("{name} was sent to {location}"))
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.router.clone().oneshot(request).await.unwrap();
        Answer {
            status: response.status(),
            headers: response.headers().clone(),
            body: response.into_body().collect().await.unwrap().to_bytes(),
        }
    }

    /// Without a session.
    async fn look(&self, path: &str) -> Answer {
        self.send(Request::get(path).body(Body::empty()).unwrap())
            .await
    }

    async fn call(&self, user: &User, method: Method, path: &str, body: Value) -> Answer {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, &user.0)
            .header(header::CONTENT_TYPE, "application/json")
            .header(REQUEST_HEADER, "1")
            .body(if body.is_null() {
                Body::empty()
            } else {
                Body::from(body.to_string())
            })
            .unwrap();
        self.send(request).await
    }

    async fn get(&self, user: &User, path: &str) -> Answer {
        self.call(user, Method::GET, path, Value::Null).await
    }

    async fn post(&self, user: &User, path: &str, body: Value) -> Answer {
        self.call(user, Method::POST, path, body).await
    }

    async fn put(&self, user: &User, path: &str, body: Value) -> Answer {
        self.call(user, Method::PUT, path, body).await
    }

    async fn delete(&self, user: &User, path: &str) -> Answer {
        self.call(user, Method::DELETE, path, Value::Null).await
    }

    async fn id(&self, user: &User) -> String {
        let me = self.get(user, "/api/me").await.ok().json();
        me["id"].as_str().unwrap().to_owned()
    }

    async fn people(&self, by: &User, path: &str) -> Value {
        self.get(by, &format!("{path}/people")).await.ok().json()
    }

    /// Ada, and the path of a new organization of hers.
    async fn organization(&self) -> (User, String) {
        let ada = self.sign_in("ada").await;
        let path = self.organization_of(&ada, "FAU Solbakken").await;
        (ada, path)
    }

    async fn organization_of(&self, user: &User, name: &str) -> String {
        let new = json!({ "name": name });
        let made = self.post(user, "/api/organizations", new).await.ok().json();
        format!("/api/organizations/{}", made["id"].as_str().unwrap())
    }

    /// The path of one more organization of `user`, who may make them.
    async fn another_organization(&self, user: &User) -> String {
        self.organization_of(user, "FAU Lia").await
    }

    /// The path of a new organization for someone else, and the token of the
    /// link for them.
    async fn organization_for(&self, by: &User, administrator: &str) -> (String, String) {
        let new = json!({"name": "FAU Bakken", "administrator": administrator});
        let made = self.post(by, "/api/organizations", new).await.ok().json();
        let path = format!("/api/organizations/{}", made["id"].as_str().unwrap());
        (path, token_of(&made["invitation"]))
    }

    /// Invites `name` with `roles`, and returns the link's token.
    async fn invite(&self, by: &User, path: &str, name: &str, roles: [bool; 2]) -> String {
        let made = self
            .post(by, &format!("{path}/invitations"), invitation(name, roles))
            .await
            .ok()
            .json();
        token_of(&made)
    }

    /// Has `name` join by an invitation of `by`.
    async fn join(&self, by: &User, path: &str, name: &str, roles: [bool; 2]) -> User {
        let token = self.invite(by, path, name, roles).await;
        let query = format!("invitation={token}&return_to=/invite/{token}");
        let (location, user) = self.sign_in_by(name, &query).await;
        assert_eq!(location, "/");
        user.unwrap()
    }

    /// Holds what `lock` locks, long enough for requests to come to wait for it.
    async fn hold(&self, lock: &'static str) {
        let mut tx = self.db.begin().await.unwrap();
        sqlx::query(lock).execute(&mut *tx).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        tx.commit().await.unwrap();
    }

    async fn users(&self) -> Vec<String> {
        sqlx::query_scalar("select name from users order by name")
            .fetch_all(&self.db)
            .await
            .unwrap()
    }
}

/// The token in the link of an invitation, as it is `made`.
fn token_of(made: &Value) -> String {
    let url = made["url"].as_str().unwrap();
    url.strip_prefix("http://kvittert.test/invite/")
        .unwrap()
        .to_owned()
}

/// `roles` are treasurer and administrator.
fn invitation(name: &str, [treasurer, administrator]: [bool; 2]) -> Value {
    json!({"name": name, "treasurer": treasurer, "administrator": administrator})
}

fn roles(roles: [bool; 2]) -> Value {
    invitation("", roles)
}

const VIEWER: [bool; 2] = [false, false];
const TREASURER: [bool; 2] = [true, false];
const ADMINISTRATOR: [bool; 2] = [false, true];

const NO_ACCESS: &str = "/signed-out?reason=no_access&return_to=%2F";

/// Every route of an organization that only administrators may use, with some
/// id where it takes one.
fn organization_routes(path: &str) -> Vec<(Method, String)> {
    let id = Uuid::new_v4();
    [
        (Method::GET, "people".to_owned()),
        (Method::PUT, "name".to_owned()),
        (Method::PUT, format!("members/{id}")),
        (Method::DELETE, format!("members/{id}")),
        (Method::POST, "invitations".to_owned()),
        (Method::DELETE, format!("invitations/{id}")),
        (Method::POST, "years/2026/opening".to_owned()),
    ]
    .map(|(method, route)| (method, format!("{path}/{route}")))
    .to_vec()
}

#[tokio::test]
async fn only_who_is_invited_or_configured_is_let_in() {
    with_app(async |app| {
        let (location, kari) = app.sign_in_by("kari", "").await;
        assert_eq!(location, NO_ACCESS);
        assert!(kari.is_none());
        // Of whom nothing is kept.
        assert_eq!(app.users().await, Vec::<String>::new());

        let (ada, path) = app.organization().await;
        let me = app.get(&ada, "/api/me").await.ok().json();
        assert_eq!(me["operator"], true);
        assert_eq!(me["language"], "en");
        let of = &me["organizations"][0];
        assert_eq!(of["name"], "FAU Solbakken");
        assert_eq!(of["administrator"], true);
        assert_eq!(of["treasurer"], false);

        let kari = app.join(&ada, &path, "kari", TREASURER).await;
        let me = app.get(&kari, "/api/me").await.ok().json();
        assert_eq!(me["name"], "kari");
        assert_eq!(me["operator"], false);
        let of = &me["organizations"][0];
        assert_eq!(of["treasurer"], true);
        assert_eq!(of["administrator"], false);
        app.post(&kari, "/api/organizations", json!({"name": "Mine"}))
            .await
            .refused(403, "not_allowed");
        // From now on without an invitation, and to where they were going.
        let (location, _) = app.sign_in_by("kari", "return_to=/events?year=2026").await;
        assert_eq!(location, "/events?year=2026");
        assert_eq!(app.users().await, ["ada", "kari"]);
    })
    .await;
}

#[tokio::test]
async fn an_invitation_is_for_one_person_once() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let token = app.invite(&ada, &path, "Kari Nordmann", TREASURER).await;
        let link = format!("/auth/invitations/{token}");
        let offer = app.look(&link).await.ok().json();
        assert_eq!(offer["organization"], "FAU Solbakken");
        assert_eq!(offer["name"], "Kari Nordmann");
        assert_eq!(offer["invitedBy"], "ada");
        assert_eq!(offer["treasurer"], true);
        // Only its hash is kept.
        let kept: Vec<u8> = sqlx::query_scalar("select token_hash from invitations")
            .fetch_one(&app.db)
            .await
            .unwrap();
        assert_eq!(kept, sign_in::hash(&token));

        // Who has access already does not use it up.
        let by = format!("invitation={token}&return_to=/invite/{token}");
        assert_eq!(app.sign_in_by("ada", &by).await.0, "/");
        let people = app.people(&ada, &path).await;
        assert_eq!(people["invitations"][0]["name"], "Kari Nordmann");
        assert_eq!(people["members"][0]["administrator"], true);

        // Two at once, as one link sent to several: one gets in.
        let (first, second) = tokio::join!(app.sign_in_by("kari", &by), app.sign_in_by("bo", &by));
        let gone = format!("/signed-out?reason=invitation_gone&return_to=%2Finvite%2F{token}");
        let mut locations = [first.0.as_str(), second.0.as_str()];
        locations.sort_unstable();
        assert_eq!(locations, ["/", gone.as_str()]);
        assert_ne!(first.1.is_some(), second.1.is_some());
        app.look(&link).await.refused(404, "not_found");
        let people = app.people(&ada, &path).await;
        assert_eq!(people["invitations"], json!([]));
        // Whoever took it is told with who it was for.
        assert_eq!(people["members"][1]["invitedAs"], "Kari Nordmann");
        assert_eq!(app.users().await.len(), 2);
    })
    .await;
}

#[tokio::test]
async fn an_organization_without_administrators_gets_one_by_the_server() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let kari = app.join(&ada, &path, "kari", TREASURER).await;
        let url = "http://kvittert.test/".parse().unwrap();
        let invite = async |organization: &str| {
            invite_administrator(&app.db, &url, organization, " Kari  N ").await
        };
        let token = |told: &str| {
            let link = told.split_whitespace().last().unwrap();
            token_of(&json!({ "url": link }))
        };

        // One of an administrator raises nobody who is in already.
        let ordinary = app.invite(&ada, &path, "Per", ADMINISTRATOR).await;
        app.sign_in_by("kari", &format!("invitation={ordinary}"))
            .await
            .1
            .unwrap();
        let people = app.people(&ada, &path).await;
        assert_eq!(people["members"][1]["administrator"], false);
        let open = people["invitations"][0]["id"].as_str().unwrap();
        app.delete(&ada, &format!("{path}/invitations/{open}"))
            .await
            .ok();

        let told = invite(" FAU  Solbakken").await.unwrap();
        assert!(told.contains("Kari N"), "{told}");
        let offer = app
            .look(&format!("/auth/invitations/{}", token(&told)))
            .await
            .ok()
            .json();
        assert_eq!(offer["invitedBy"], Value::Null);
        let open = app.people(&ada, &path).await["invitations"][0].clone();
        assert_eq!(open["invitedBy"], Value::Null);
        assert_eq!(open["administrator"], true);

        // Of no use to who is one, and not used up by them.
        let by = format!("invitation={}", token(&told));
        app.sign_in_by("ada", &by).await.1.unwrap();
        // A member becomes one, and stays what they were.
        app.sign_in_by("kari", &by).await.1.unwrap();
        let people = app.people(&kari, &path).await;
        assert_eq!(people["invitations"], json!([]));
        let [first, second] = &people["members"].as_array().unwrap()[..] else {
            panic!("{people}");
        };
        assert_eq!(first["byServer"], false);
        assert_eq!(second["byServer"], true);
        assert_eq!(second["treasurer"], true);
        assert_eq!(second["administrator"], true);
        let log: Vec<(String, Option<String>)> = sqlx::query_as(
            "select c.kind, u.name from changes c left join users u on u.id = c.user_id
             order by c.id desc limit 2",
        )
        .fetch_all(&app.db)
        .await
        .unwrap();
        assert_eq!(
            log,
            [
                ("roles_changed".to_owned(), Some("kari".to_owned())),
                ("invited".to_owned(), None)
            ]
        );
        // The same link again is of no use.
        assert!(app.sign_in_by("bo", &by).await.1.is_none());

        // By its ID, for someone new; administrators can withdraw it.
        let told = invite(path.rsplit('/').next().unwrap()).await.unwrap();
        let by = format!("invitation={}", token(&told));
        assert!(app.sign_in_by("bo", &by).await.1.is_some());
        let told = invite("FAU Solbakken").await.unwrap();
        let open = app.people(&ada, &path).await["invitations"][0]["id"].clone();
        let open = format!("{path}/invitations/{}", open.as_str().unwrap());
        app.delete(&ada, &open).await.ok();
        let by = format!("invitation={}", token(&told));
        assert!(app.sign_in_by("liv", &by).await.1.is_none());

        // It is no way back for who is an administrator no longer.
        let told = invite("FAU Solbakken").await.unwrap();
        let member = format!("{path}/members/{}", app.id(&ada).await);
        app.put(&kari, &member, roles(VIEWER)).await.ok();
        let people = app.people(&kari, &path).await;
        assert_eq!(people["invitations"], json!([]));
        let by = format!("invitation={}", token(&told));
        app.sign_in_by("ada", &by).await.1.unwrap();
        app.get(&ada, &format!("{path}/people"))
            .await
            .refused(403, "not_allowed");
    })
    .await;
}

#[tokio::test]
async fn the_server_invites_only_where_it_is_clear_and_needed() {
    with_app(async |app| {
        let (ada, _) = app.organization().await;
        let url = "http://kvittert.test/".parse().unwrap();
        let refused = async |organization: &str, name: &str| {
            let made = invite_administrator(&app.db, &url, organization, name).await;
            made.unwrap_err().to_string()
        };
        assert!(refused("FAU Sol", "Kari").await.contains("no organization"));
        assert!(refused("FAU Solbakken", " ").await.contains("a name"));
        app.organization_for(&ada, "Kari").await;
        let waits = refused("FAU Bakken", "Kari").await;
        assert!(waits.contains("http://kvittert.test/ledgers"), "{waits}");
        app.organization_of(&ada, "FAU Solbakken").await;
        assert!(refused("FAU Solbakken", "Kari").await.contains("several"));
        let made: i64 =
            sqlx::query_scalar("select count(*) from invitations where created_by is null")
                .fetch_one(&app.db)
                .await
                .unwrap();
        assert_eq!(made, 0);
    })
    .await;
}

#[tokio::test]
async fn an_invitation_past_its_time_or_withdrawn_is_none() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let late = app.invite(&ada, &path, "Liv", VIEWER).await;
        sqlx::query("update invitations set expires_at = now()")
            .execute(&app.db)
            .await
            .unwrap();
        let withdrawn = app.invite(&ada, &path, "Nico", VIEWER).await;
        let people = app.people(&ada, &path).await;
        assert_eq!(people["invitations"][0]["expired"], false);
        assert_eq!(people["invitations"][1]["expired"], true);
        let id = people["invitations"][0]["id"].as_str().unwrap();
        app.delete(&ada, &format!("{path}/invitations/{id}"))
            .await
            .ok();
        for token in [&late, &withdrawn, "made-up"] {
            app.look(&format!("/auth/invitations/{token}"))
                .await
                .refused(404, "not_found");
            let (location, user) = app.sign_in_by("liv", &format!("invitation={token}")).await;
            assert_eq!(location, "/signed-out?reason=invitation_gone&return_to=%2F");
            assert!(user.is_none());
        }
        // Who has access is let in all the same, as by a link used before.
        let (location, _) = app.sign_in_by("ada", &format!("invitation={late}")).await;
        assert_eq!(location, "/");
        app.look(&format!("/auth/login?invitation={}", "a".repeat(101)))
            .await
            .refused(404, "not_found");
    })
    .await;
}

#[tokio::test]
async fn a_sign_in_is_good_for_one_session() {
    with_app(async |app| {
        let (callback, cookie) = app.start("ada", "return_to=/people").await;
        let (location, ada) = app.come_back(&callback, &cookie).await;
        assert_eq!(location, "/people");
        assert!(ada.is_some());
        let (location, again) = app.come_back(&callback, &cookie).await;
        assert_eq!(location, "/signed-out?reason=expired&return_to=%2Fpeople");
        assert!(again.is_none());
    })
    .await;
}

#[tokio::test]
async fn sessions_expire_and_end_at_sign_out() {
    with_app(async |app| {
        let ada = app.sign_in("ada").await;
        let elsewhere = app.sign_in("ada").await;
        let answer = app.post(&ada, "/auth/logout", Value::Null).await.ok();
        let location = answer.json()["location"].as_str().unwrap().to_owned();
        assert!(location.contains("/logout?"), "{location}");
        let me = async |user| app.get(user, "/api/me").await;
        me(&ada).await.refused(401, "unauthenticated");
        me(&elsewhere).await.ok();
        for table in ["sessions", "login_callbacks"] {
            let past = format!("update {table} set expires_at = now()");
            sqlx::raw_sql(AssertSqlSafe(past))
                .execute(&app.db)
                .await
                .unwrap();
        }
        me(&elsewhere).await.refused(401, "unauthenticated");
        clean_up_once(&app.db).await;
        let left: i64 = sqlx::query_scalar(
            "select (select count(*) from sessions) + (select count(*) from login_callbacks)",
        )
        .fetch_one(&app.db)
        .await
        .unwrap();
        assert_eq!(left, 0);
    })
    .await;
}

#[tokio::test]
async fn an_organization_exists_only_for_its_members() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let bo = app.join(&ada, &path, "bo", ADMINISTRATOR).await;
        let kari = app.join(&ada, &path, "kari", TREASURER).await;
        let other = app.another_organization(&ada).await;
        let nobody = User("kvittert_session=made-up".to_owned());

        let body = invitation("Liv", VIEWER);
        let routes = organization_routes(&other);
        for (method, route) in routes.into_iter().chain(books::routes(&other)) {
            let answer = app.call(&nobody, method.clone(), &route, body.clone());
            answer.await.refused(401, "unauthenticated");
            // To an administrator of another, as if it were not there.
            let answer = app.call(&bo, method, &route, body.clone()).await;
            answer.refused(404, "not_found");
        }
        for (method, route) in organization_routes(&path) {
            let answer = app.call(&kari, method, &route, body.clone()).await;
            answer.refused(403, "not_allowed");
        }
        app.get(&bo, "/api/organizations/none/people")
            .await
            .refused(404, "not_found");

        // Nor can one reach into another by its own.
        let (kari_id, bo_id) = (app.id(&kari).await, app.id(&bo).await);
        app.invite(&ada, &path, "Liv", VIEWER).await;
        let people = app.people(&ada, &path).await;
        let liv = people["invitations"][0]["id"].as_str().unwrap();
        app.put(&ada, &format!("{other}/members/{kari_id}"), roles(VIEWER))
            .await
            .refused(404, "not_found");
        for route in [format!("members/{bo_id}"), format!("invitations/{liv}")] {
            app.delete(&ada, &format!("{other}/{route}"))
                .await
                .refused(404, "not_found");
        }
        let people = app.people(&ada, &other).await;
        assert_eq!(people["members"].as_array().unwrap().len(), 1);
        assert_eq!(people["invitations"], json!([]));
        let people = app.people(&ada, &path).await;
        assert_eq!(people["members"].as_array().unwrap().len(), 3);
    })
    .await;
}

#[tokio::test]
async fn who_is_removed_is_out_at_once() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let kari = app.join(&ada, &path, "kari", ADMINISTRATOR).await;
        let member = format!("{path}/members/{}", app.id(&kari).await);
        app.delete(&ada, &member).await.ok();
        let me = async || app.get(&kari, "/api/me").await;
        me().await.refused(401, "unauthenticated");
        assert_eq!(app.sign_in_by("kari", "").await.0, NO_ACCESS);
        // Still known, by what they did.
        assert_eq!(app.users().await, ["ada", "kari"]);

        // The session they had is none, as they are let in again.
        app.join(&ada, &path, "kari", VIEWER).await;
        me().await.refused(401, "unauthenticated");
        app.delete(&ada, &member).await.ok();
        app.delete(&ada, &member).await.refused(404, "not_found");
    })
    .await;
}

#[tokio::test]
async fn an_organization_keeps_an_administrator() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let of = async |user: &User| format!("{path}/members/{}", app.id(user).await);
        let ada_path = of(&ada).await;
        for answer in [
            app.put(&ada, &ada_path, roles(TREASURER)).await,
            app.delete(&ada, &ada_path).await,
        ] {
            answer.refused(409, "last_administrator");
        }
        // Being the treasurer as well is another matter.
        app.put(&ada, &ada_path, roles([true, true])).await.ok();

        let bo = app.join(&ada, &path, "bo", ADMINISTRATOR).await;
        let bo_path = of(&bo).await;
        // Each takes it from the other at once: one of them stays.
        let (first, second) = tokio::join!(
            app.put(&ada, &bo_path, roles(VIEWER)),
            app.put(&bo, &ada_path, roles(VIEWER))
        );
        assert!(
            first.status.is_success() != second.status.is_success(),
            "{} {}",
            first.status,
            second.status
        );
        let administrators: i64 =
            sqlx::query_scalar("select count(*) from members where administrator")
                .fetch_one(&app.db)
                .await
                .unwrap();
        assert_eq!(administrators, 1);
    })
    .await;
}

#[tokio::test]
async fn an_email_no_longer_configured_makes_no_organizations() {
    with_app(async |app| {
        let ada = app.sign_in("ada").await;
        let operator = async || app.get(&ada, "/api/me").await.ok().json()["operator"].clone();
        let restart = async |email: &str| {
            forget_operators(&app.db, &[email.to_owned()])
                .await
                .unwrap();
        };
        restart("ada@kvittert.test").await;
        assert_eq!(operator().await, true);
        app.another_organization(&ada).await;
        restart("bo@kvittert.test").await;
        assert_eq!(operator().await, false);
        app.post(&ada, "/api/organizations", json!({"name": "FAU Bakken"}))
            .await
            .refused(403, "not_allowed");
    })
    .await;
}

#[tokio::test]
async fn one_can_be_in_several_organizations() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let other = app.another_organization(&ada).await;
        let kari = app.join(&ada, &path, "kari", TREASURER).await;
        let token = app.invite(&ada, &other, "Kari", ADMINISTRATOR).await;
        let query = format!("invitation={token}");
        let (_, again) = app.sign_in_by("kari", &query).await;
        assert!(again.is_some());

        let me = app.get(&kari, "/api/me").await.ok().json();
        let mine: Vec<_> = me["organizations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|each| (each["name"].clone(), each["administrator"].clone()))
            .collect();
        assert_eq!(
            mine,
            [
                (json!("FAU Lia"), json!(true)),
                (json!("FAU Solbakken"), json!(false))
            ]
        );
        app.people(&kari, &other).await;
        app.get(&kari, &format!("{path}/people"))
            .await
            .refused(403, "not_allowed");

        // Out of one is not out of the other, nor signed out.
        let member = format!("{path}/members/{}", app.id(&kari).await);
        app.delete(&ada, &member).await.ok();
        app.get(&kari, &format!("{path}/books"))
            .await
            .refused(404, "not_found");
        app.get(&kari, &format!("{other}/books")).await.ok();
    })
    .await;
}

#[tokio::test]
async fn who_makes_one_for_others_has_no_way_into_it() {
    with_app(async |app| {
        let ada = app.sign_in("ada").await;
        let waiting = async || app.get(&ada, "/api/organizations").await.ok().json();
        let (path, lost) = app.organization_for(&ada, "Kari").await;
        assert_eq!(waiting().await[0]["name"], "FAU Bakken");
        assert_eq!(waiting().await[0]["invited"], "Kari");
        assert_eq!(waiting().await[0]["expired"], false);

        // A new link is in place of the one before.
        let first = format!("{path}/first-invitation");
        let made = app.post(&ada, &first, json!({"name": "Kari"})).await.ok();
        let token = token_of(&made.json());
        let gone = app.sign_in_by("kari", &format!("invitation={lost}")).await;
        assert!(gone.1.is_none());
        let (_, kari) = app.sign_in_by("kari", &format!("invitation={token}")).await;
        let kari = kari.unwrap();
        assert_eq!(
            app.people(&kari, &path).await["members"][0]["administrator"],
            true
        );

        // From now on there is nothing they can do with it.
        assert_eq!(waiting().await, json!([]));
        app.post(&ada, &first, json!({"name": "Ada"}))
            .await
            .refused(404, "not_found");
        app.delete(&ada, &path).await.refused(404, "not_found");
        for route in ["books", "people"] {
            app.get(&ada, &format!("{path}/{route}"))
                .await
                .refused(404, "not_found");
        }
        let me = app.get(&ada, "/api/me").await.ok().json();
        assert_eq!(me["organizations"], json!([]));

        // Only who is named makes them, or knows which there are to come.
        app.post(&kari, &first, json!({"name": "Bo"}))
            .await
            .refused(403, "not_allowed");
        app.delete(&kari, &path).await.refused(403, "not_allowed");
        app.get(&kari, "/api/organizations")
            .await
            .refused(403, "not_allowed");
    })
    .await;
}

#[tokio::test]
async fn the_room_each_takes_is_told_without_a_way_in() {
    with_app(async |app| {
        let (ada, own) = app.organization().await;
        let (path, token) = app.organization_for(&ada, "Kari").await;
        let all = async || app.get(&ada, "/api/storage").await.ok().json();
        // Not of one that nobody has come to.
        assert_eq!(all().await["organizations"].as_array().unwrap().len(), 1);
        let (_, kari) = app.sign_in_by("kari", &format!("invitation={token}")).await;
        let kari = kari.unwrap();
        for size in [1000, 234] {
            sqlx::query(
                "insert into receipts (organization_id, name, media_type, content, uploaded_by)
                 values ($1, 'a.pdf', 'application/pdf', $2, $3)",
            )
            .bind(path.rsplit('/').next().unwrap().parse::<Uuid>().unwrap())
            .bind(vec![0_u8; size])
            .bind(app.id(&kari).await.parse::<Uuid>().unwrap())
            .execute(&app.db)
            .await
            .unwrap();
        }

        let mut told = all().await;
        assert!(told["database"].as_i64().unwrap() > 1234);
        for each in told["organizations"].as_array_mut().unwrap() {
            let each = each.as_object_mut().unwrap();
            let id = each.remove("id").unwrap();
            assert!(
                [&own, &path]
                    .iter()
                    .any(|path| path.ends_with(id.as_str().unwrap()))
            );
            let made = each.remove("madeAt").unwrap();
            assert!(made.as_str().unwrap().starts_with("20"), "{made}");
        }
        // The largest first, and nothing more than this.
        assert_eq!(
            told["organizations"],
            json!([
                {"name": "FAU Bakken", "receipts": 2, "bytes": 1234},
                {"name": "FAU Solbakken", "receipts": 0, "bytes": 0},
            ])
        );
        app.get(&kari, "/api/storage")
            .await
            .refused(403, "not_allowed");

        let of = |path: &str| format!("{path}/storage");
        let used = app.get(&kari, &of(&path)).await.ok().json();
        assert_eq!(used, json!({"receipts": 2, "bytes": 1234}));
        let used = app.get(&ada, &of(&own)).await.ok().json();
        assert_eq!(used, json!({"receipts": 0, "bytes": 0}));
        app.get(&ada, &of(&path)).await.refused(404, "not_found");
        let liv = app.join(&ada, &own, "liv", TREASURER).await;
        app.get(&liv, &of(&own)).await.refused(403, "not_allowed");
    })
    .await;
}

#[tokio::test]
async fn who_comes_to_one_shuts_out_who_made_it_at_once() {
    with_app(async |app| {
        let ada = app.sign_in("ada").await;
        for turn in 0..6 {
            let (path, token) = app.organization_for(&ada, "Kari").await;
            let (callback, cookie) = app
                .start(&format!("kari{turn}"), &format!("invitation={token}"))
                .await;
            let change = async {
                if turn % 2 == 0 {
                    app.delete(&ada, &path).await
                } else {
                    let first = format!("{path}/first-invitation");
                    app.post(&ada, &first, json!({"name": "Ada"})).await
                }
            };
            // Both wait for this, and then for each other.
            let held = app.hold("select from organizations for update");
            let (changed, (_, kari), ()) =
                tokio::join!(change, app.come_back(&callback, &cookie), held);
            // One or the other, and never both.
            if kari.is_some() {
                changed.refused(404, "not_found");
            } else {
                changed.ok();
            }
        }
    })
    .await;
}

#[tokio::test]
async fn one_that_nobody_came_to_can_be_withdrawn() {
    with_app(async |app| {
        let ada = app.sign_in("ada").await;
        let (path, token) = app.organization_for(&ada, "Kari").await;
        app.delete(&ada, &path).await.ok();
        app.delete(&ada, &path).await.refused(404, "not_found");
        app.post(
            &ada,
            &format!("{path}/first-invitation"),
            json!({"name": "Kari"}),
        )
        .await
        .refused(404, "not_found");
        let list = app.get(&ada, "/api/organizations").await.ok().json();
        assert_eq!(list, json!([]));
        let (_, kari) = app.sign_in_by("kari", &format!("invitation={token}")).await;
        assert!(kari.is_none());

        // The link of who may no longer make any is of no use.
        let (_, token) = app.organization_for(&ada, "Kari").await;
        let offer = format!("/auth/invitations/{token}");
        app.look(&offer).await.ok();
        forget_operators(&app.db, &[]).await.unwrap();
        app.look(&offer).await.refused(404, "not_found");
        let by = format!("invitation={token}");
        assert!(app.sign_in_by("kari", &by).await.1.is_none());

        // Whoever else may make them sees that there is none.
        let bo: Uuid = sqlx::query_scalar(
            "insert into users (issuer, subject, provider, name, email_verified, language)
             values ('elsewhere', 'bo', 'oidc', 'bo', false, 'nb') returning id",
        )
        .fetch_one(&app.db)
        .await
        .unwrap();
        sqlx::query("update invitations set created_by = $1")
            .bind(bo)
            .execute(&app.db)
            .await
            .unwrap();
        let ada = app.sign_in("ada").await;
        let list = app.get(&ada, "/api/organizations").await.ok().json();
        assert_eq!(list[0]["invited"], Value::Null);
    })
    .await;
}

#[tokio::test]
async fn an_operator_who_is_refused_is_one_no_longer() {
    with_app(async |app| {
        let ada = app.sign_in("ada").await;
        // As if the email were of another account now, which it is not
        // vouched for.
        let other = "update users set subject = 'kari'";
        sqlx::query(other).execute(&app.db).await.unwrap();
        assert_eq!(app.sign_in_by("kari", "").await.0, NO_ACCESS);
        app.get(&ada, "/api/me")
            .await
            .refused(401, "unauthenticated");
        let sessions: i64 = sqlx::query_scalar("select count(*) from sessions")
            .fetch_one(&app.db)
            .await
            .unwrap();
        assert_eq!(sessions, 0);
    })
    .await;
}

#[tokio::test]
async fn invitations_go_with_the_administrator_who_made_them() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let kept = app.invite(&ada, &path, "Liv", VIEWER).await;
        let bo = app.join(&ada, &path, "bo", ADMINISTRATOR).await;
        let member = format!("{path}/members/{}", app.id(&bo).await);
        let gone = async |token: &str| {
            let (location, user) = app.sign_in_by("bo", &format!("invitation={token}")).await;
            assert_eq!(location, "/signed-out?reason=invitation_gone&return_to=%2F");
            assert!(user.is_none());
        };

        // Not as they are given another role besides.
        let spare = app.invite(&bo, &path, "Bo", ADMINISTRATOR).await;
        app.put(&ada, &member, roles([true, true])).await.ok();
        let people = app.people(&ada, &path).await;
        assert_eq!(people["invitations"].as_array().unwrap().len(), 2);
        app.put(&ada, &member, roles(VIEWER)).await.ok();
        app.look(&format!("/auth/invitations/{spare}"))
            .await
            .refused(404, "not_found");

        app.put(&ada, &member, roles(ADMINISTRATOR)).await.ok();
        let spare = app.invite(&bo, &path, "Bo", ADMINISTRATOR).await;
        app.delete(&ada, &member).await.ok();
        gone(&spare).await;
        // Those of others stay, and what became of these is told.
        app.look(&format!("/auth/invitations/{kept}")).await.ok();
        let withdrawn: i64 = sqlx::query_scalar(
            "select count(*) from changes c join users u on u.id = c.user_id
             where c.kind = 'invitation_withdrawn' and u.name = 'ada'",
        )
        .fetch_one(&app.db)
        .await
        .unwrap();
        assert_eq!(withdrawn, 2);
    })
    .await;
}

#[tokio::test]
async fn an_invitation_is_used_or_withdrawn() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        for turn in 0..5 {
            let token = app.invite(&ada, &path, "Liv", VIEWER).await;
            let people = app.people(&ada, &path).await;
            let id = people["invitations"][0]["id"].as_str().unwrap();
            let route = format!("{path}/invitations/{id}");
            let (callback, cookie) = app
                .start(&format!("liv{turn}"), &format!("invitation={token}"))
                .await;
            // Both wait for this, and then for each other.
            let held = app.hold("select from organizations for update");
            let (withdrawn, (location, user), ()) = tokio::join!(
                app.delete(&ada, &route),
                app.come_back(&callback, &cookie),
                held
            );
            // One or the other, and never neither for being in the way.
            if user.is_some() {
                withdrawn.refused(404, "not_found");
            } else {
                withdrawn.ok();
                assert!(location.contains("invitation_gone"), "{location}");
            }
        }
    })
    .await;
}

#[tokio::test]
async fn who_comes_back_starts_with_no_old_sessions() {
    let two = |config: &mut Config| config.operator_emails.push("bo@kvittert.test".to_owned());
    with_config(two, async |app| {
        let (ada, path) = app.organization().await;
        // Whose session outlasts being let in, which it no longer is of use for.
        let bo = app.sign_in("bo").await;
        forget_operators(&app.db, &["ada@kvittert.test".to_owned()])
            .await
            .unwrap();
        app.get(&bo, "/api/me")
            .await
            .refused(401, "unauthenticated");
        // This server still names bo, so they come back by another name.
        sqlx::query("update users set subject = 'liv' where name = 'bo'")
            .execute(&app.db)
            .await
            .unwrap();
        let again = app.join(&ada, &path, "liv", VIEWER).await;
        app.get(&again, "/api/me").await.ok();
        app.get(&bo, "/api/me")
            .await
            .refused(401, "unauthenticated");
    })
    .await;
}

#[tokio::test]
async fn no_session_starts_as_one_is_removed() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        for _ in 0..5 {
            let kari = app.join(&ada, &path, "kari", VIEWER).await;
            let member = format!("{path}/members/{}", app.id(&kari).await);
            let (callback, cookie) = app.start("kari", "").await;
            // Both wait for this, and then for each other.
            let held = app.hold("select from users where name = 'kari' for update");
            let (removed, _, ()) = tokio::join!(
                app.delete(&ada, &member),
                app.come_back(&callback, &cookie),
                held
            );
            removed.ok();
            let sessions: i64 = sqlx::query_scalar(
                "select count(*) from sessions s join users u on u.id = s.user_id
                 where u.name = 'kari'",
            )
            .fetch_one(&app.db)
            .await
            .unwrap();
            assert_eq!(sessions, 0);
        }
    })
    .await;
}

#[tokio::test]
async fn an_invitation_is_kept_as_one_chooses_a_provider() {
    let two = |config: &mut Config| {
        config.providers.github = Some(GithubConfig {
            client_id: "kvittert".to_owned(),
            client_secret: Secret("secret".to_owned()),
            web_url: "http://127.0.0.1:1".parse().unwrap(),
            api_url: "http://127.0.0.1:1".parse().unwrap(),
        });
    };
    with_config(two, async |app| {
        let answer = app.look("/auth/login?invitation=a-b_c").await;
        assert_eq!(answer.location(), "/invite/a-b_c");
        app.look("/auth/login?invitation=%2F%2Fevil.test")
            .await
            .refused(404, "not_found");
        let answer = app.look("/auth/login").await;
        assert_eq!(answer.location(), "/sign-in?return_to=%2F");
    })
    .await;
}

#[tokio::test]
async fn what_is_done_is_kept_for_good() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let kari = app.join(&ada, &path, "kari", VIEWER).await;
        let member = format!("{path}/members/{}", app.id(&kari).await);
        app.put(&ada, &member, roles(TREASURER)).await.ok();
        app.delete(&ada, &member).await.ok();
        app.invite(&ada, &path, "Liv", VIEWER).await;
        let people = app.people(&ada, &path).await;
        let liv = people["invitations"][0]["id"].as_str().unwrap();
        app.delete(&ada, &format!("{path}/invitations/{liv}"))
            .await
            .ok();
        let changes: Vec<String> = sqlx::query_scalar(
            "select u.name || ' ' || c.kind from changes c join users u on u.id = c.user_id
             order by c.id",
        )
        .fetch_all(&app.db)
        .await
        .unwrap();
        assert_eq!(
            changes,
            [
                "ada organization_made",
                "ada invited",
                "kari joined",
                "ada roles_changed",
                "ada member_removed",
                "ada invited",
                "ada invitation_withdrawn",
            ]
        );
        for change in [
            "update changes set kind = 'joined'",
            "delete from changes",
            "truncate changes",
        ] {
            let error = sqlx::query(change).execute(&app.db).await.unwrap_err();
            assert!(error.to_string().contains("only added to"), "{error}");
        }
    })
    .await;
}

#[tokio::test]
async fn an_organization_can_get_another_name() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let kari = app.join(&ada, &path, "kari", TREASURER).await;
        let route = format!("{path}/name");
        for (name, code) in [(" ", "required"), (&*"a".repeat(101), "too_long")] {
            app.put(&ada, &route, json!({ "name": name }))
                .await
                .refused(422, code);
        }
        let new = json!({"name": " FAU  Solbakken skole "});
        app.put(&ada, &route, new.clone()).await.ok();
        // The same again is no change.
        app.put(&ada, &route, new).await.ok();
        let me = app.get(&kari, "/api/me").await.ok().json();
        assert_eq!(me["organizations"][0]["name"], "FAU Solbakken skole");
        let changes: Vec<Value> =
            sqlx::query_scalar("select detail from changes where kind = 'organization_renamed'")
                .fetch_all(&app.db)
                .await
                .unwrap();
        assert_eq!(
            changes,
            [json!({"was": "FAU Solbakken", "is": "FAU Solbakken skole"})]
        );
    })
    .await;
}

#[tokio::test]
async fn who_makes_organizations_can_change_their_names() {
    with_app(async |app| {
        let ada = app.sign_in("ada").await;
        let (path, token) = app.organization_for(&ada, "Kari").await;
        let route = format!("{path}/name");
        let name = |name: &str| json!({ "name": name });
        // Also before anyone has come to it.
        app.put(&ada, &route, name("FAU Bakke")).await.ok();
        let (_, kari) = app.sign_in_by("kari", &format!("invitation={token}")).await;
        let kari = kari.unwrap();
        app.put(&ada, &route, name("FAU Bakken skole")).await.ok();

        // Its administrators are told, and can change it again.
        let renamed = async || app.people(&kari, &path).await["renamed"].clone();
        let told = renamed().await;
        assert_eq!(told["was"], "FAU Bakke");
        assert_eq!(told["by"], "ada");
        assert_eq!(told["operator"], true);
        app.put(&kari, &route, name("FAU Bakken")).await.ok();
        let told = renamed().await;
        assert_eq!(told["was"], "FAU Bakken skole");
        assert_eq!(told["by"], "kari");
        assert_eq!(told["operator"], false);

        // It is no way in, and of no use for who is only in it, or in none.
        app.get(&ada, &format!("{path}/people"))
            .await
            .refused(404, "not_found");
        let liv = app.join(&kari, &path, "liv", TREASURER).await;
        app.put(&liv, &route, name("Livs"))
            .await
            .refused(403, "not_allowed");
        let own = app.another_organization(&ada).await;
        app.put(&kari, &format!("{own}/name"), name("Karis"))
            .await
            .refused(404, "not_found");

        // By who is both, it is as one of its own; and not as only a member.
        let of_own = async || app.people(&ada, &own).await["renamed"]["operator"].clone();
        app.put(&ada, &format!("{own}/name"), name("FAU Li"))
            .await
            .ok();
        assert_eq!(of_own().await, false);
        let bo = app.join(&ada, &own, "bo", ADMINISTRATOR).await;
        let member = format!("{own}/members/{}", app.id(&ada).await);
        app.put(&bo, &member, roles(VIEWER)).await.ok();
        app.put(&ada, &format!("{own}/name"), name("FAU Lia"))
            .await
            .ok();
        assert_eq!(app.people(&bo, &own).await["renamed"]["operator"], true);

        let (gone, _) = app.organization_for(&ada, "Bo").await;
        app.delete(&ada, &gone).await.ok();
        app.put(&ada, &format!("{gone}/name"), name("FAU Lia"))
            .await
            .refused(404, "not_found");
    })
    .await;
}

#[tokio::test]
async fn names_are_lines_and_invitations_are_few() {
    with_app(async |app| {
        let (ada, path) = app.organization().await;
        let invitations = format!("{path}/invitations");
        for (name, code) in [(" ", "required"), (&*"a".repeat(101), "too_long")] {
            app.post(&ada, &invitations, invitation(name, VIEWER))
                .await
                .refused(422, code);
        }
        let spaced = invitation(" Kari\n Nordmann ", VIEWER);
        app.post(&ada, &invitations, spaced).await.ok();
        let people = app.people(&ada, &path).await;
        assert_eq!(people["invitations"][0]["name"], "Kari Nordmann");
        for _ in 1..50 {
            app.invite(&ada, &path, "Liv", VIEWER).await;
        }
        app.post(&ada, &invitations, invitation("Liv", VIEWER))
            .await
            .refused(409, "too_many_invitations");
    })
    .await;
}

#[tokio::test]
async fn a_language_is_kept_with_the_person() {
    with_app(async |app| {
        let ada = app.sign_in("ada").await;
        let language = json!({"language": "nb"});
        app.put(&ada, "/api/me/language", language).await.ok();
        // Whatever the browser asks for the next time.
        let again = app.sign_in("ada").await;
        let me = app.get(&again, "/api/me").await.ok().json();
        assert_eq!(me["language"], "nb");
        app.put(&ada, "/api/me/language", json!({"language": "de"}))
            .await
            .refused(400, "bad_request");
    })
    .await;
}

#[tokio::test]
async fn forged_requests_are_refused() {
    with_app(async |app| {
        let ada = app.sign_in("ada").await;
        for path in ["/api/organizations", "/auth/logout"] {
            let request = Request::post(path)
                .header(header::COOKIE, &ada.0)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"name": "FAU"}"#))
                .unwrap();
            app.send(request).await.refused(403, "forged_request");
        }
        app.get(&ada, "/api/me").await.ok();
    })
    .await;
}

#[tokio::test]
async fn the_ui_is_served_at_every_path_but_the_apis() {
    with_app(async |app| {
        for path in ["/", "/invite/abc", "/signed-out?reason=expired"] {
            let answer = app.look(path).await;
            assert_eq!(answer.status, 200, "{path}");
            assert_eq!(answer.headers[header::CACHE_CONTROL], "no-cache");
            assert!(answer.headers.contains_key(header::CONTENT_SECURITY_POLICY));
            assert!(answer.body.starts_with(b"<!doctype html>"), "{path}");
        }
        let asset = app.look("/assets/app.js").await;
        assert_eq!(
            asset.headers[header::CACHE_CONTROL],
            "public, max-age=31536000, immutable"
        );
        for path in ["/assets/absent.js", "/favicon.ico", "/robots.txt"] {
            assert_eq!(app.look(path).await.status, 404, "{path}");
        }
        app.look("/api/absent").await.refused(404, "not_found");
        let answer = app.look("/readyz").await;
        assert_eq!(answer.status, 200);
        assert_eq!(answer.headers[header::CACHE_CONTROL], "no-store");
    })
    .await;
}

#[tokio::test]
async fn a_database_that_never_comes_ends_the_wait() {
    let url = "postgres://kvittert@127.0.0.1:1/kvittert";
    let error = db::connect(url, 1, Duration::from_secs(1))
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("gave up"), "{error:#}");
}
