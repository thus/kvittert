//! Signing in at fake providers: how each is asked, and whom of what it
//! answers is believed.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use axum::{
    Form, Json, Router,
    extract::Query,
    http::{HeaderMap, StatusCode, header},
    response::Response,
    routing::{get, post},
};
use serde_json::{Value, json};
use sign_in::{
    Arrival, CallbackQuery, Identity, Provider, Settings, SignIn, StartQuery,
    config::{ClientConfig, GithubConfig, OidcConfig, OidcKind, Providers, Secret},
};
use url::Url;

fn sign_in(providers: &Providers) -> SignIn {
    SignIn::new(Settings {
        app: "app",
        public_url: &"http://app.test".parse().unwrap(),
        providers,
        session_lifetime: Duration::from_secs(60),
        secret: b"a secret for the tests alone",
    })
    .unwrap()
}

fn oidc(issuer: &str, internal: Option<&str>) -> Providers {
    Providers {
        oidc: Some(OidcConfig {
            issuer: issuer.to_owned(),
            internal_url: internal.map(|url| url.parse().unwrap()),
            client_id: "app".to_owned(),
            client_secret: Secret("secret".to_owned()),
            scopes: vec!["openid".to_owned(), "groups".to_owned()],
            groups_claim: Some("groups".to_owned()),
            name: None,
            kind: OidcKind::Organization,
        }),
        ..Providers::default()
    }
}

fn location(response: &Response) -> &str {
    response.headers()[header::LOCATION].to_str().unwrap()
}

/// The cookie that `response` sets first, as a browser sends it.
fn cookie(response: &Response) -> String {
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
    cookie.split(';').next().unwrap().to_owned()
}

fn params(url: &str) -> HashMap<String, String> {
    let url: Url = url.parse().unwrap();
    url.query_pairs().into_owned().collect()
}

/// Starts to sign in. Returns where that leads, and the sign-in's cookie.
async fn start(sign_in: &SignIn, query: StartQuery) -> (String, String) {
    let sent = sign_in
        .start(query, Some("a note".to_owned()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(sent.status(), StatusCode::SEE_OTHER);
    (location(&sent).to_owned(), cookie(&sent))
}

/// Comes back with `query` and `cookie`: who that is, or where one is sent.
async fn arrive(sign_in: &SignIn, query: &str, cookie: &str) -> Result<Arrival, String> {
    let uri = format!("/auth/callback?{query}").parse().unwrap();
    let Query(query) = Query::<CallbackQuery>::try_from_uri(&uri).unwrap();
    let mut headers = HeaderMap::new();
    headers.insert(header::COOKIE, cookie.parse().unwrap());
    let arrived = sign_in.arrive(&headers, query).await.unwrap();
    arrived.map_err(|answer| location(&answer).to_owned())
}

/// Signs in with `code`, or else the nonce, which the fake providers of
/// OpenID Connect take as the code.
async fn identify(sign_in: &SignIn, code: Option<&str>) -> Result<Identity, String> {
    let (url, cookie) = start(sign_in, StartQuery::default()).await;
    let params = params(&url);
    let code = code.unwrap_or_else(|| &params["nonce"]);
    let query = format!("code={code}&state={}", params["state"]);
    Ok(arrive(sign_in, &query, &cookie).await?.identity)
}

const FAILED: &str = "/signed-out?reason=failed&return_to=%2F";

/// Who a fake provider signs in, and how it does.
type Person = Arc<Mutex<Value>>;

fn person(value: Value) -> Person {
    Arc::new(Mutex::new(value))
}

fn set(person: &Person, key: &str, value: Value) {
    person.lock().unwrap()[key] = value;
}

/// Serves `provider`, made for where it is, and returns that.
async fn serve(provider: impl FnOnce(&str) -> Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let provider = provider(&at);
    tokio::spawn(async move { axum::serve(listener, provider).await });
    at
}

/// The key of the fake providers that sign with RS256, made for these tests
/// alone.
const RSA_KEY: &str = include_str!("id-token-key.pem");

/// `RSA_KEY` by each of the names `kids` lists.
fn jwks(kids: &Value) -> Value {
    use openidconnect::{JsonWebKeyId, PrivateSigningKey, core::CoreRsaPrivateSigningKey};
    let keys: Vec<_> = kids
        .as_array()
        .into_iter()
        .flatten()
        .map(|kid| {
            let kid = JsonWebKeyId::new(kid.as_str().unwrap().to_owned());
            let key = CoreRsaPrivateSigningKey::from_pem(RSA_KEY, Some(kid));
            key.unwrap().as_verification_key()
        })
        .collect();
    json!({ "keys": keys })
}

/// An ID token from `issuer` of `person`'s `sub`, with `claims`, signed with
/// the client's secret, or with `RSA_KEY` named by `person`'s `kid`. Its
/// audience is this client, or `person`'s `aud`.
fn id_token(issuer: &str, person: &Value, nonce: &str, claims: &Value) -> String {
    use openidconnect::{
        AdditionalClaims, Audience, IdToken, IdTokenClaims, IssuerUrl, JsonWebKeyId, Nonce,
        StandardClaims, SubjectIdentifier,
        core::{
            CoreGenderClaim, CoreHmacKey, CoreJweContentEncryptionAlgorithm,
            CoreJwsSigningAlgorithm, CoreRsaPrivateSigningKey,
        },
    };

    type Token =
        IdToken<Extra, CoreGenderClaim, CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm>;

    #[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
    struct Extra {
        #[serde(flatten)]
        claims: serde_json::Map<String, Value>,
    }
    impl AdditionalClaims for Extra {}

    let now = SystemTime::now();
    let subject = person["sub"].as_str().unwrap().to_owned();
    let audience = person["aud"].as_str().unwrap_or("app").to_owned();
    let claims = IdTokenClaims::new(
        IssuerUrl::new(issuer.to_owned()).unwrap(),
        vec![Audience::new(audience)],
        (now + Duration::from_secs(60)).into(),
        now.into(),
        StandardClaims::new(SubjectIdentifier::new(subject)),
        Extra {
            claims: claims.as_object().cloned().unwrap(),
        },
    )
    .set_nonce(Some(Nonce::new(nonce.to_owned())));
    if let Some(kid) = person["kid"].as_str() {
        let kid = JsonWebKeyId::new(kid.to_owned());
        let key = CoreRsaPrivateSigningKey::from_pem(RSA_KEY, Some(kid)).unwrap();
        let algorithm = CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256;
        Token::new(claims, &key, algorithm, None, None)
    } else {
        let algorithm = CoreJwsSigningAlgorithm::HmacSha256;
        Token::new(claims, &CoreHmacKey::new("secret"), algorithm, None, None)
    }
    .unwrap()
    .to_string()
}

/// A provider of OpenID Connect that signs in `person`, with their name,
/// `email` and `groups` in the userinfo alone, which fails if those are
/// "broken". Its keys are those `published` names, and `keys_asked` counts
/// how often it is asked for them. It is of `issuer`, if that is not where
/// it is.
async fn provider(person: &Person, issuer: Option<&str>) -> String {
    let person = person.clone();
    let issuer = issuer.map(str::to_owned);
    serve(move |at| {
        let issuer = issuer.unwrap_or_else(|| at.to_owned());
        let metadata = json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{issuer}/auth"),
            "token_endpoint": format!("{issuer}/token"),
            "userinfo_endpoint": format!("{issuer}/userinfo"),
            "jwks_uri": format!("{issuer}/keys"),
            "end_session_endpoint": format!("{issuer}/logout"),
            "response_types_supported": ["code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["RS256", "HS256"],
        });
        let (of_keys, of_token) = (person.clone(), person.clone());
        let keys = async move || {
            let mut person = of_keys.lock().unwrap();
            person["keys_asked"] = json!(person["keys_asked"].as_u64().unwrap_or(0) + 1);
            Json(jwks(&person["published"]))
        };
        let token = async move |Form(form): Form<HashMap<String, String>>| {
            let person = of_token.lock().unwrap().clone();
            let id_token = id_token(&issuer, &person, &form["code"], &json!({}));
            Json(json!({"access_token": "a", "token_type": "bearer", "id_token": id_token}))
        };
        let userinfo = async move || {
            let person = person.lock().unwrap().clone();
            if person["groups"] == "broken" {
                return Err(StatusCode::BAD_GATEWAY);
            }
            Ok(Json(json!({
                "sub": person["sub"],
                "name": "Pat",
                "email": person["email"],
                "email_verified": true,
                "groups": person["groups"],
            })))
        };
        Router::new()
            .route(
                "/.well-known/openid-configuration",
                get(async move || Json(metadata)),
            )
            .route("/keys", get(keys))
            .route("/token", post(token))
            .route("/userinfo", get(userinfo))
    })
    .await
}

#[tokio::test]
async fn a_sign_in_is_bound_to_its_browser() {
    let who = person(json!({"sub": "pat", "email": "pat@app.test", "groups": ["staff"]}));
    let issuer = provider(&who, None).await;
    let sign_in = sign_in(&oidc(&issuer, None));
    let query = || StartQuery {
        return_to: Some("/events?year=2026".to_owned()),
        ..StartQuery::default()
    };
    let (url, cookie) = start(&sign_in, query()).await;
    assert!(url.starts_with(&format!("{issuer}/auth?")), "{url}");
    let asked = params(&url);
    assert_eq!(asked["response_type"], "code");
    assert_eq!(asked["scope"], "openid groups");
    assert_eq!(asked["code_challenge_method"], "S256");
    assert_eq!(asked["redirect_uri"], "http://app.test/auth/callback");

    // From another browser, one with another sign-in, and by another state.
    let expired = "/signed-out?reason=expired&return_to=%2F";
    let own = format!("code={}&state={}", asked["nonce"], asked["state"]);
    let (_, other) = start(&sign_in, query()).await;
    let value = cookie.split_once('=').unwrap().1;
    let moved = format!("app_login_wrong={value}");
    for (query, cookie) in [
        (own.as_str(), "a=b"),
        (&own, &other),
        ("code=c&state=wrong", &moved),
    ] {
        assert_eq!(arrive(&sign_in, query, cookie).await.unwrap_err(), expired);
    }

    // Which is not in the way of the sign-in itself.
    let both = format!("{other}; {cookie}");
    let arrival = arrive(&sign_in, &own, &both).await.unwrap();
    assert_eq!(arrival.note(), Some("a note"));
    assert_eq!(arrival.return_to(), "/events?year=2026");
    let identity = &arrival.identity;
    assert_eq!(
        (identity.issuer.as_str(), identity.subject.as_str()),
        (issuer.as_str(), "pat")
    );
    assert_eq!(identity.name, "Pat");
    assert_eq!(identity.verified_emails, ["pat@app.test"]);
    assert_eq!(identity.groups, ["staff"]);

    // The token of another sign-in, whose nonce it has, is refused.
    let failed = "/signed-out?reason=failed&return_to=%2Fevents%3Fyear%3D2026";
    let wrong = format!("code=other&state={}", asked["state"]);
    assert_eq!(arrive(&sign_in, &wrong, &cookie).await.unwrap_err(), failed);
    let refused = format!("error=access_denied&state={}", asked["state"]);
    assert_eq!(
        arrive(&sign_in, &refused, &cookie).await.unwrap_err(),
        failed.replace("failed", "refused")
    );
    // Nor is anyone let in without the groups they have being known.
    set(&who, "groups", json!("broken"));
    assert_eq!(arrive(&sign_in, &own, &cookie).await.unwrap_err(), failed);

    let let_in = sign_in.admit(&arrival, "token", "/events").unwrap();
    assert_eq!(location(&let_in), "/events");
    let cookies: Vec<_> = let_in
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .collect();
    assert_eq!(
        cookies[1],
        "app_session=token; Path=/; HttpOnly; SameSite=Lax; Max-Age=60"
    );
}

#[tokio::test]
async fn an_unreachable_provider_is_told_of() {
    let sign_in = sign_in(&oidc("http://127.0.0.1:1", None));
    let sent = sign_in.start(StartQuery::default(), None).await.unwrap();
    assert_eq!(
        location(&sent.unwrap()),
        "/signed-out?reason=provider_unavailable&return_to=%2F"
    );
    // Signing out is of the application all the same.
    let answer = sign_in.sign_out(Provider::Oidc).await.unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
}

#[tokio::test]
async fn keys_are_asked_for_again_only_for_a_token_of_another_and_seldom() {
    let who = person(json!({"sub": "pat", "groups": [], "kid": "k1", "published": ["k1"]}));
    let issuer = provider(&who, None).await;
    let sign_in = sign_in(&oidc(&issuer, None));
    let asked = || who.lock().unwrap()["keys_asked"].as_u64().unwrap_or(0);
    let gets_in = async || identify(&sign_in, None).await.is_ok();
    assert!(gets_in().await);
    assert!(gets_in().await);
    assert_eq!(asked(), 1);
    // A token for another sign-in is not one of another key.
    assert!(identify(&sign_in, Some("other")).await.is_err());
    assert_eq!(asked(), 1);

    // The provider signs with a new key, which it has since.
    set(&who, "published", json!(["k1", "k2"]));
    set(&who, "kid", json!("k2"));
    assert!(gets_in().await);
    assert_eq!(asked(), 2);

    // Tokens of a key it does not have are refused, and have it asked again
    // at most once in a while.
    set(&who, "kid", json!("k3"));
    assert!(!gets_in().await);
    assert!(!gets_in().await);
    assert_eq!(asked(), 2);
    set(&who, "kid", json!("k2"));
    assert!(gets_in().await);
    assert_eq!(asked(), 2);
}

#[tokio::test]
async fn the_organizations_provider_is_reached_by_its_internal_url() {
    // Its issuer is where browsers find it, which the server cannot reach.
    let issuer = "http://id.app.test/dex";
    let who = person(json!({"sub": "pat", "groups": [], "kid": "k1", "published": ["k1"]}));
    let at = provider(&who, Some(issuer)).await;
    let sign_in = sign_in(&oidc(issuer, Some(&at)));
    let (url, _) = start(&sign_in, StartQuery::default()).await;
    assert!(url.starts_with(&format!("{issuer}/auth?")), "{url}");
    let identity = identify(&sign_in, None).await.unwrap();
    assert_eq!(identity.issuer, issuer);
}

/// A fake GitHub, which takes the code "good".
async fn github(person: &Person) -> String {
    let token = async |Form(form): Form<HashMap<String, String>>| {
        let good = form["code"] == "good"
            && form["client_id"] == "app"
            && form["client_secret"] == "secret"
            && form["redirect_uri"] == "http://app.test/auth/callback"
            && !form["code_verifier"].is_empty();
        // With 200, as GitHub does.
        Json(if good {
            json!({"access_token": "gh-token", "token_type": "bearer"})
        } else {
            json!({"error": "bad_verification_code"})
        })
    };
    let answer = |of: &'static str| {
        let person = person.clone();
        async move |headers: HeaderMap| {
            let authorized = headers
                .get(header::AUTHORIZATION)
                .is_some_and(|value| value == "Bearer gh-token")
                && headers.contains_key(header::USER_AGENT);
            if authorized {
                Ok(Json(person.lock().unwrap()[of].clone()))
            } else {
                Err(StatusCode::UNAUTHORIZED)
            }
        }
    };
    let github = Router::new()
        .route("/login/oauth/access_token", post(token))
        .route("/user", get(answer("user")))
        .route("/user/emails", get(answer("emails")));
    serve(|_| github).await
}

#[tokio::test]
async fn github_signs_in_by_the_numeric_id_and_verified_emails() {
    let who = person(json!({
        "user": {"id": 4242, "login": "pat-gh", "name": null, "email": null},
        "emails": [
            {"email": "pat@app.test", "primary": true, "verified": false},
            {"email": "work@app.test", "primary": false, "verified": true},
        ],
    }));
    let url: Url = github(&who).await.parse().unwrap();
    let only = Providers {
        github: Some(GithubConfig {
            client_id: "app".to_owned(),
            client_secret: Secret("secret".to_owned()),
            web_url: url.clone(),
            api_url: url.clone(),
        }),
        ..Providers::default()
    };
    let github = sign_in(&only);
    let query = StartQuery {
        switch: true,
        ..StartQuery::default()
    };
    let (to, _) = start(&github, query).await;
    let authorize = format!("{url}login/oauth/authorize?");
    assert!(to.starts_with(&authorize), "{to}");
    let asked = params(&to);
    assert_eq!(asked["scope"], "read:user user:email");
    assert_eq!(asked["code_challenge_method"], "S256");
    assert_eq!(asked["prompt"], "select_account");

    assert_eq!(identify(&github, Some("bad")).await.unwrap_err(), FAILED);
    let identity = identify(&github, Some("good")).await.unwrap();
    assert_eq!(identity.provider, Provider::Github);
    assert_eq!(identity.issuer, "https://github.com");
    assert_eq!(identity.subject, "4242");
    assert_eq!(identity.name, "pat-gh");
    assert_eq!(identity.verified_emails, ["work@app.test"]);

    // Of two, which one is asked, and one there is not is none.
    let both = sign_in(&Providers {
        github: only.github,
        ..oidc("http://127.0.0.1:1", None)
    });
    let sent = both.start(StartQuery::default(), None).await.unwrap();
    assert_eq!(location(&sent.unwrap()), "/sign-in?return_to=%2F");
    let query = StartQuery {
        provider: Some(Provider::Google),
        ..StartQuery::default()
    };
    assert!(both.start(query, None).await.unwrap().is_none());
    assert_eq!(
        json!(both.buttons()),
        json!([
            {"id": "oidc", "name": null, "kind": "organization"},
            {"id": "github", "name": null},
        ])
    );
}

/// A fake Microsoft, of every tenant: its discovery names `{tenantid}` for
/// the issuer, and its ID tokens have the issuer of `person`'s `iss`.
async fn microsoft(person: &Person) -> String {
    let person = person.clone();
    serve(|base| {
        let metadata = json!({
            "issuer": format!("{base}/{{tenantid}}/v2.0"),
            "authorization_endpoint": format!("{base}/common/oauth2/v2.0/authorize"),
            "token_endpoint": format!("{base}/common/oauth2/v2.0/token"),
            "jwks_uri": format!("{base}/common/discovery/v2.0/keys"),
            "response_types_supported": ["code"],
            "subject_types_supported": ["pairwise"],
            "id_token_signing_alg_values_supported": ["RS256", "HS256"],
        });
        let token = async move |Form(form): Form<HashMap<String, String>>| {
            let person = person.lock().unwrap().clone();
            let mut claims = json!({
                "tid": person["tid"],
                "name": "Pat Microsoft",
                "email": person["email"],
            });
            if !person["xms_edov"].is_null() {
                claims["xms_edov"] = person["xms_edov"].clone();
            }
            let issuer = person["iss"].as_str().unwrap();
            let id_token = id_token(issuer, &person, &form["code"], &claims);
            Json(json!({"access_token": "a", "token_type": "bearer", "id_token": id_token}))
        };
        Router::new()
            .route(
                "/common/v2.0/.well-known/openid-configuration",
                get(async move || Json(metadata)),
            )
            .route(
                "/common/discovery/v2.0/keys",
                get(async || Json(jwks(&json!(["k1"])))),
            )
            .route("/common/oauth2/v2.0/token", post(token))
    })
    .await
}

#[tokio::test]
async fn microsoft_tokens_are_checked_by_the_issuer_of_their_tenant() {
    const CONSUMERS: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";
    let tenant = "72f988bf-86f1-41af-91ab-2d7cd011db47";
    let who = person(json!({"sub": "pat", "email": "pat@app.test", "tid": tenant}));
    let base = microsoft(&who).await;
    let sign_in = sign_in(&Providers {
        microsoft: Some(ClientConfig {
            client_id: "app".to_owned(),
            client_secret: Secret("secret".to_owned()),
            url: base.parse().unwrap(),
        }),
        ..Providers::default()
    });
    let of_tenant = |tenant: &str| json!(format!("{base}/{tenant}/v2.0"));
    // Of another tenant than the token's own.
    for wrong in [CONSUMERS, "{tenantid}"] {
        set(&who, "iss", of_tenant(wrong));
        assert_eq!(identify(&sign_in, None).await.unwrap_err(), FAILED);
    }

    // A work account, whose email is not vouched for until the owner of its
    // domain is verified.
    set(&who, "iss", of_tenant(tenant));
    let identity = identify(&sign_in, None).await.unwrap();
    assert_eq!(identity.name, "Pat Microsoft");
    assert_eq!(identity.verified_emails, Vec::<String>::new());
    set(&who, "xms_edov", json!(true));
    let identity = identify(&sign_in, None).await.unwrap();
    assert_eq!(identity.verified_emails, ["pat@app.test"]);

    // A personal account: of a domain that anyone could have made one of,
    // not vouched for enough to give rights; of Outlook.com, it is.
    set(&who, "xms_edov", Value::Null);
    set(&who, "tid", json!(CONSUMERS));
    set(&who, "iss", of_tenant(CONSUMERS));
    let identity = identify(&sign_in, None).await.unwrap();
    assert_eq!(identity.verified_emails, Vec::<String>::new());
    set(&who, "email", json!("pat@outlook.com"));
    // As Microsoft signs, by the keys it publishes.
    set(&who, "kid", json!("k1"));
    let identity = identify(&sign_in, None).await.unwrap();
    assert_eq!(identity.verified_emails, ["pat@outlook.com"]);
    // But not a token for another application.
    set(&who, "aud", json!("another-app"));
    assert_eq!(identify(&sign_in, None).await.unwrap_err(), FAILED);
}
