//! Signing in, with the organization's OpenID Connect provider or with
//! Google, Microsoft or GitHub, for the Axum servers that share it.
//!
//! The server is the client (authorization code with PKCE): no token
//! reaches the browser, which holds an opaque session cookie only.
//!
//! This crate finds out who signs in. Who is let in, and what a session
//! gives, is the application's: it has the routes, `/auth/callback` among
//! them, keeps its people and sessions, and has a page at `/signed-out`,
//! which tells by its `reason` why a sign-in ended, and one at `/sign-in`,
//! with a button for each provider. Its database has this table, from which
//! it deletes what is past its time:
//!
//! ```sql
//! create table login_callbacks (
//!     state_hash bytea primary key,
//!     expires_at timestamptz not null
//! );
//! ```

pub mod config;
mod cookies;
mod github;
mod oidc;
mod seal;

use std::time::Duration;

use anyhow::Context;
use axum::{
    Json,
    http::{HeaderMap, HeaderValue, header},
    response::{AppendHeaders, IntoResponse, Redirect, Response},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as BASE64};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use url::Url;

pub use cookies::{hash, random_token};

use config::{OidcKind, Providers};
use cookies::Cookies;
use github::Github;
use oidc::Oidc;
use seal::Seal;

/// What one signs in with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Provider {
    /// The organization's own.
    Oidc,
    Google,
    Microsoft,
    Github,
}

impl Provider {
    /// As in the configuration, and in APIs.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Oidc => "oidc",
            Self::Google => "google",
            Self::Microsoft => "microsoft",
            Self::Github => "github",
        }
    }
}

/// Who signed in, as the provider says.
#[derive(Clone, Debug)]
pub struct Identity {
    pub provider: Provider,
    /// With `subject`, who they are, whatever else changes.
    pub issuer: String,
    pub subject: String,
    pub name: String,
    pub email: Option<String>,
    /// Whether `email` is theirs, as far as the provider tells.
    pub email_verified: bool,
    /// The emails that the provider vouches are theirs, enough to give
    /// rights by.
    pub verified_emails: Vec<String>,
    /// Of the organization's provider alone, if the application uses them.
    pub groups: Vec<String>,
}

impl Identity {
    /// The one of `emails`, as `Providers::emails` reads them, that the
    /// provider vouches is theirs.
    #[must_use]
    pub fn listed<'a>(&self, emails: &'a [String]) -> Option<&'a String> {
        self.verified_emails.iter().find_map(|email| {
            let email = email.to_lowercase();
            let of_provider = format!("{}:{email}", self.provider.name());
            emails
                .iter()
                .find(|entry| **entry == of_provider || **entry == email)
        })
    }
}

/// What a sign-in's start leaves for its callback.
struct Started {
    url: Url,
    csrf_state: String,
    nonce: String,
    pkce_verifier: String,
}

/// What an application signs in with.
#[derive(Clone, Copy, Debug)]
pub struct Settings<'a> {
    /// Its name in cookies and to providers, as `annual_wheel`.
    pub app: &'a str,
    pub public_url: &'a Url,
    pub providers: &'a Providers,
    pub session_lifetime: Duration,
    /// Seals sign-ins under way: as another takes its place, they have to
    /// be started again.
    pub secret: &'a [u8],
}

/// The providers that are configured, and the cookies of an application.
#[derive(Debug)]
pub struct SignIn {
    oidc: Option<Oidc>,
    google: Option<Oidc>,
    microsoft: Option<Oidc>,
    github: Option<Github>,
    /// What the organization's provider is called, if it is configured so.
    oidc_name: Option<String>,
    oidc_kind: OidcKind,
    cookies: Cookies,
    seal: Seal,
    public_url: Url,
    session_seconds: i64,
}

/// A provider one can sign in with, for a page with a button for each.
#[derive(Debug, Serialize)]
pub struct ProviderButton {
    pub id: Provider,
    /// None for the UI's own name.
    pub name: Option<String>,
    /// Of the organization's, for the UI to name it by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<OidcKind>,
}

/// How long a sign-in may take at the provider.
const LOGIN_MINUTES: i64 = 10;
/// The longest address a sign-in returns to, which its cookie holds.
const MAX_RETURN_TO: usize = 2048;

/// The start of a sign-in, as `/auth/login` is asked for it.
#[derive(Debug, Default, Deserialize)]
pub struct StartQuery {
    pub return_to: Option<String>,
    /// Asks which account to use, after one without access.
    #[serde(default)]
    pub switch: bool,
    /// Needed if more than one is configured.
    pub provider: Option<Provider>,
}

/// What a provider sends a browser back to `/auth/callback` with.
#[derive(Debug, Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

/// A sign-in under way, which its browser keeps, sealed, in the cookie of
/// its state: who only starts one stores nothing here.
#[derive(Debug, Serialize, Deserialize)]
struct Attempt {
    state: String,
    nonce: String,
    pkce_verifier: String,
    return_to: String,
    provider: Provider,
    /// In seconds since 1970.
    expires: i64,
    /// What the application is to have back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

impl Attempt {
    fn seal(&self, seal: &Seal) -> anyhow::Result<String> {
        Ok(BASE64.encode(seal.seal(&serde_json::to_vec(self)?)))
    }

    /// The attempt of `state` that `sealed` is, if it is one, and not past
    /// its time.
    fn open(seal: &Seal, sealed: &str, state: &str) -> Option<Self> {
        let plain = seal.open(&BASE64.decode(sealed).ok()?)?;
        let attempt: Self = serde_json::from_slice(&plain).ok()?;
        let now = OffsetDateTime::now_utc().unix_timestamp();
        (attempt.state == state && attempt.expires > now).then_some(attempt)
    }
}

/// Someone back from the provider, for the application to let in or not.
#[derive(Debug)]
pub struct Arrival {
    pub identity: Identity,
    attempt: Attempt,
    clear: HeaderValue,
}

impl Arrival {
    /// What the application gave as the sign-in started.
    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.attempt.note.as_deref()
    }

    /// Where they were on their way to.
    #[must_use]
    pub fn return_to(&self) -> &str {
        &self.attempt.return_to
    }

    /// Whether this is the first time the sign-in comes back with an
    /// identity, which it is taken to be from now on: each is good for one
    /// session. To be asked before one is started; the provider takes each
    /// code once, too.
    pub async fn is_first(&self, db: &PgPool) -> sqlx::Result<bool> {
        let kept = sqlx::query(
            "insert into login_callbacks (state_hash, expires_at) values ($1, to_timestamp($2))
             on conflict do nothing",
        )
        .bind(hash(&self.attempt.state))
        .bind(self.attempt.expires)
        .execute(db)
        .await?;
        Ok(kept.rows_affected() == 1)
    }

    /// Turns them away, to the page that tells why, by `reason`.
    #[must_use]
    pub fn refuse(&self, reason: &str) -> Response {
        failed(&self.clear, reason, &self.attempt.return_to)
    }
}

impl SignIn {
    /// Does not contact the providers, which may start after this server.
    pub fn new(settings: Settings<'_>) -> anyhow::Result<Self> {
        let Settings {
            app,
            public_url: url,
            providers,
            session_lifetime,
            secret,
        } = settings;
        Ok(Self {
            oidc: providers
                .oidc
                .as_ref()
                .map(|oidc| Oidc::organization(oidc, url))
                .transpose()?,
            google: providers
                .google
                .as_ref()
                .map(|google| Oidc::google(google, url))
                .transpose()?,
            microsoft: providers
                .microsoft
                .as_ref()
                .map(|microsoft| Oidc::microsoft(microsoft, url))
                .transpose()?,
            github: providers
                .github
                .as_ref()
                .map(|github| Github::new(github, url, app))
                .transpose()?,
            oidc_name: providers.oidc.as_ref().and_then(|oidc| oidc.name.clone()),
            oidc_kind: providers
                .oidc
                .as_ref()
                .map(|oidc| oidc.kind)
                .unwrap_or_default(),
            cookies: Cookies::new(app, url.scheme() == "https"),
            seal: Seal::new(app, secret),
            public_url: url.clone(),
            session_seconds: i64::try_from(session_lifetime.as_secs())
                .context("the session lifetime is out of range")?,
        })
    }

    /// In the order of their buttons.
    fn configured(&self) -> Vec<Provider> {
        [
            (Provider::Oidc, self.oidc.is_some()),
            (Provider::Google, self.google.is_some()),
            (Provider::Microsoft, self.microsoft.is_some()),
            (Provider::Github, self.github.is_some()),
        ]
        .into_iter()
        .filter_map(|(provider, configured)| configured.then_some(provider))
        .collect()
    }

    fn oidc(&self, provider: Provider) -> Option<&Oidc> {
        match provider {
            Provider::Oidc => self.oidc.as_ref(),
            Provider::Google => self.google.as_ref(),
            Provider::Microsoft => self.microsoft.as_ref(),
            Provider::Github => None,
        }
    }

    /// The providers one can sign in with, for the page that asks which.
    #[must_use]
    pub fn buttons(&self) -> Vec<ProviderButton> {
        self.configured()
            .into_iter()
            .map(|id| {
                let oidc = id == Provider::Oidc;
                ProviderButton {
                    id,
                    name: self.oidc_name.clone().filter(|_| oidc),
                    kind: oidc.then_some(self.oidc_kind),
                }
            })
            .collect()
    }

    /// Sends a browser to the provider, or, if there are more and none is
    /// asked for, to the page with a button for each. The application has
    /// `note` back as they arrive, but not by way of that page: who has one
    /// names the provider. None for a provider there is not.
    pub async fn start(
        &self,
        query: StartQuery,
        note: Option<String>,
    ) -> anyhow::Result<Option<Response>> {
        let return_to = self.local_path(query.return_to.as_deref().unwrap_or("/"));
        let configured = self.configured();
        let provider = match (query.provider, configured.as_slice()) {
            (Some(provider), _) if configured.contains(&provider) => provider,
            (Some(_), _) => return Ok(None),
            (None, [only]) => *only,
            (None, _) => {
                let mut params = url::form_urlencoded::Serializer::new(String::new());
                params.append_pair("return_to", &return_to);
                if query.switch {
                    params.append_pair("switch", "true");
                }
                let page = format!("/sign-in?{}", params.finish());
                return Ok(Some(Redirect::to(&page).into_response()));
            }
        };
        let started = match self.start_at(provider, query.switch).await {
            Ok(started) => started,
            Err(error) => {
                tracing::error!(?provider, "cannot start a sign-in: {error:#}");
                let told = signed_out("provider_unavailable", &return_to);
                return Ok(Some(told.into_response()));
            }
        };
        let attempt = Attempt {
            state: started.csrf_state,
            nonce: started.nonce,
            pkce_verifier: started.pkce_verifier,
            return_to,
            provider,
            expires: OffsetDateTime::now_utc().unix_timestamp() + LOGIN_MINUTES * 60,
            note,
        };
        let cookie = self.cookies.set(
            &self.cookies.login(&attempt.state),
            &attempt.seal(&self.seal)?,
            LOGIN_MINUTES * 60,
        )?;
        let sent = (
            AppendHeaders([(header::SET_COOKIE, cookie)]),
            Redirect::to(started.url.as_str()),
        );
        Ok(Some(sent.into_response()))
    }

    async fn start_at(&self, provider: Provider, switch: bool) -> anyhow::Result<Started> {
        if let (Provider::Github, Some(github)) = (provider, &self.github) {
            return github.start(switch);
        }
        let oidc = self.oidc(provider).context("not configured")?;
        oidc.start(switch).await
    }

    /// Who comes back from the provider; or what to answer, if it is nobody.
    pub async fn arrive(
        &self,
        headers: &HeaderMap,
        query: CallbackQuery,
    ) -> anyhow::Result<Result<Arrival, Response>> {
        let state = query.state.unwrap_or_default();
        let name = self.cookies.login(&state);
        let attempt = cookies::read(headers, &name)
            .and_then(|sealed| Attempt::open(&self.seal, sealed, &state));
        let Some(attempt) = attempt else {
            return Ok(Err(signed_out("expired", "/").into_response()));
        };
        let clear = self.cookies.set(&name, "", 0)?;
        let Some(code) = query.code else {
            tracing::warn!(
                error = query.error,
                description = query.error_description,
                "the provider refused a sign-in"
            );
            return Ok(Err(failed(&clear, "refused", &attempt.return_to)));
        };
        Ok(match self.identify(&attempt, code).await {
            Ok(identity) => Ok(Arrival {
                identity,
                attempt,
                clear,
            }),
            Err(error) => {
                tracing::error!(provider = ?attempt.provider, "a sign-in failed: {error:#}");
                Err(failed(&clear, "failed", &attempt.return_to))
            }
        })
    }

    async fn identify(&self, attempt: &Attempt, code: String) -> anyhow::Result<Identity> {
        let verifier = attempt.pkce_verifier.clone();
        if let (Provider::Github, Some(github)) = (attempt.provider, &self.github) {
            return github.finish(code, verifier).await;
        }
        let oidc = self.oidc(attempt.provider).context("not configured")?;
        oidc.finish(code, attempt.nonce.clone(), verifier).await
    }

    /// Lets `arrival` in with the session of `token`, and sends them on `to`
    /// a path of this site.
    pub fn admit(&self, arrival: &Arrival, token: &str, to: &str) -> anyhow::Result<Response> {
        let session = self
            .cookies
            .set(&self.cookies.session(), token, self.session_seconds)?;
        Ok((
            AppendHeaders([
                (header::SET_COOKIE, arrival.clear.clone()),
                (header::SET_COOKIE, session),
            ]),
            Redirect::to(to),
        )
            .into_response())
    }

    /// The token of the session that a request is of.
    #[must_use]
    pub fn session<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        cookies::read(headers, &self.cookies.session())
    }

    /// Takes the session's cookie away, once the application has ended the
    /// session, and tells the UI where the browser goes next: to the sign-out
    /// of `provider`, if it has one, which leads back here. Only the
    /// organization's has: signing out of one's Google or Microsoft account
    /// would sign out of much else besides.
    pub async fn sign_out(&self, provider: Provider) -> anyhow::Result<Response> {
        let url = match (provider, &self.oidc) {
            (Provider::Oidc, Some(oidc)) => oidc.logout_url().await.unwrap_or_else(|error| {
                tracing::warn!("cannot sign out at the provider: {error:#}");
                None
            }),
            _ => None,
        };
        let location = url.map_or_else(|| "/signed-out".to_owned(), Into::into);
        let clear = self.cookies.set(&self.cookies.session(), "", 0)?;
        Ok((
            AppendHeaders([(header::SET_COOKIE, clear)]),
            Json(SignedOut { location }),
        )
            .into_response())
    }

    /// `path` if it stays on this site, or the front page, so that a link to
    /// the sign-in cannot lead anywhere else; and the front page for a path
    /// so long that a cookie could not hold it.
    fn local_path(&self, path: &str) -> String {
        let same_site = |url: &Url| url.origin() == self.public_url.origin();
        match self.public_url.join(path) {
            Ok(url)
                if path.len() <= MAX_RETURN_TO
                    && same_site(&url)
                    && !url.path().starts_with("//") =>
            {
                let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
                Some(format!("{}{query}", url.path())).filter(|path| path.len() <= MAX_RETURN_TO)
            }
            _ => None,
        }
        .unwrap_or_else(|| "/".to_owned())
    }
}

#[derive(Serialize)]
struct SignedOut {
    location: String,
}

fn failed(clear: &HeaderValue, reason: &str, return_to: &str) -> Response {
    (
        AppendHeaders([(header::SET_COOKIE, clear.clone())]),
        signed_out(reason, return_to),
    )
        .into_response()
}

/// The page that tells why, from which a sign-in leads to `return_to`.
fn signed_out(reason: &str, return_to: &str) -> Redirect {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("reason", reason)
        .append_pair("return_to", return_to)
        .finish();
    Redirect::to(&format!("/signed-out?{query}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_returns_to_this_site_only() {
        let public_url: Url = "http://app.test".parse().unwrap();
        let sign_in = SignIn::new(Settings {
            app: "app",
            public_url: &public_url,
            providers: &Providers::default(),
            session_lifetime: Duration::from_secs(60),
            secret: b"secret",
        })
        .unwrap();
        assert_eq!(
            sign_in.local_path("/events/3?year=2026"),
            "/events/3?year=2026"
        );
        for elsewhere in [
            "https://evil.test/",
            "//evil.test/",
            "/\\evil.test",
            "\\\\evil.test",
            "/.//evil.test",
            "javascript:alert(1)",
            &format!("/{}", "a".repeat(MAX_RETURN_TO)),
            // Which grows as it is read.
            &format!("/{}", " ".repeat(MAX_RETURN_TO / 2)),
        ] {
            let path = sign_in.local_path(elsewhere);
            assert!(
                path.starts_with('/') && !path.starts_with("//") && !path.contains('\\'),
                "{elsewhere} gave {path}"
            );
            assert_eq!(
                public_url.join(&path).unwrap().origin(),
                public_url.origin()
            );
            assert!(path.len() <= MAX_RETURN_TO, "{elsewhere} gave {path}");
        }
        let longest = format!("/{}", "a".repeat(MAX_RETURN_TO - 1));
        assert_eq!(sign_in.local_path(&longest), longest);
    }

    #[test]
    fn a_sign_in_opens_for_its_state_alone_and_in_time() {
        let seal = Seal::new("app", b"secret");
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let attempt = |expires| Attempt {
            state: "s".to_owned(),
            nonce: "n".to_owned(),
            pkce_verifier: "v".to_owned(),
            return_to: "/".to_owned(),
            provider: Provider::Oidc,
            expires,
            note: Some("invitation".to_owned()),
        };
        let sealed = attempt(now + 60).seal(&seal).unwrap();
        let opened = Attempt::open(&seal, &sealed, "s").unwrap();
        assert_eq!(opened.note.as_deref(), Some("invitation"));
        assert!(Attempt::open(&seal, &sealed, "t").is_none());
        assert!(Attempt::open(&Seal::new("app", b"other"), &sealed, "s").is_none());
        let past = attempt(now - 1).seal(&seal).unwrap();
        assert!(Attempt::open(&seal, &past, "s").is_none());
    }

    #[test]
    fn an_email_is_listed_as_its_provider_vouches_for_it() {
        let identity = |provider, verified: &[&str]| Identity {
            provider,
            issuer: String::new(),
            subject: String::new(),
            name: String::new(),
            // Which counts for nothing by itself.
            email: Some("bo@app.test".to_owned()),
            email_verified: true,
            verified_emails: verified.iter().map(|each| (*each).to_owned()).collect(),
            groups: Vec::new(),
        };
        let emails = ["google:ada@gmail.com", "bo@app.test"].map(str::to_owned);
        let listed = |provider, verified: &[&str]| {
            identity(provider, verified)
                .listed(&emails)
                .map(String::as_str)
        };
        assert_eq!(
            listed(Provider::Google, &["Ada@Gmail.com"]),
            Some("google:ada@gmail.com")
        );
        assert_eq!(listed(Provider::Github, &["ada@gmail.com"]), None);
        assert_eq!(
            listed(Provider::Github, &["bo@app.test"]),
            Some("bo@app.test")
        );
        assert_eq!(listed(Provider::Google, &[]), None);
    }
}
