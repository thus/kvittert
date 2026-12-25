//! Accounts for a parents' council: the API, sign-in and UI.

mod access;
mod api;
mod auth;
mod changes;
pub mod config;
pub mod db;
pub mod error;
mod health;
mod invite;
pub mod language;

use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    Router,
    body::Body,
    extract::{DefaultBodyLimit, MatchedPath, Request},
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use sign_in::{Settings, SignIn};
use sqlx::PgPool;
use tower::{ServiceExt, service_fn};
use tower_http::{
    compression::CompressionLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

pub use access::forget_operators;
pub use invite::invite_administrator;

use crate::{config::Config, error::Error};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

#[derive(Clone, Debug)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    sign_in: Arc<SignIn>,
}

impl AppState {
    pub fn new(db: PgPool, config: Config) -> anyhow::Result<Self> {
        let sign_in = SignIn::new(Settings {
            app: "kvittert",
            public_url: &config.public_url,
            providers: &config.providers,
            session_lifetime: config.session_lifetime,
            // Of this process alone: one server runs, and who is signing in
            // as it starts again has only to start over.
            secret: sign_in::random_token().as_bytes(),
        })?;
        Ok(Self {
            db,
            sign_in: Arc::new(sign_in),
            config: Arc::new(config),
        })
    }
}

/// The most a request may hold.
const MAX_BYTES: usize = 1024 * 1024;

pub fn router(state: AppState) -> Router {
    let api = api::routes().layer(middleware::from_fn(require_own_request));
    let auth = auth::routes().layer(middleware::from_fn(require_own_request));
    Router::new()
        .merge(health::routes())
        .merge(auth)
        .nest("/api", api)
        .layer(middleware::map_response(no_store))
        .fallback_service(ui(&state.config))
        .layer(DefaultBodyLimit::max(MAX_BYTES))
        .layer(CompressionLayer::new())
        .layer(middleware::map_response(security_headers))
        .layer(middleware::from_fn(time_out))
        .layer(TraceLayer::new_for_http().make_span_with(span))
        .with_state(state)
}

/// Names a request in the log by its route alone, as addresses have the
/// tokens of invitations and the codes of sign-ins.
fn span(request: &Request) -> tracing::Span {
    let route = request.extensions().get::<MatchedPath>();
    let route = route.map_or("", MatchedPath::as_str);
    tracing::debug_span!("request", method = %request.method(), route)
}

/// Deletes sessions, sign-ins and unused receipts past their time, now and every hour.
pub async fn clean_up(db: PgPool) {
    let mut hourly = tokio::time::interval(Duration::from_hours(1));
    loop {
        hourly.tick().await;
        clean_up_once(&db).await;
    }
}

pub async fn clean_up_once(db: &PgPool) {
    if let Err(error) = auth::delete_expired(db).await {
        tracing::error!("cannot delete what is past its time: {error}");
    }
}

/// The built UI: its files, and its page for every other path, which the
/// UI's own router reads. A missing file is not found: an icon or a
/// robots.txt that is the page would only confuse who asked.
fn ui(config: &Config) -> Router {
    let assets = Router::new()
        .fallback_service(ServeDir::new(config.ui_dir.join("assets")))
        .layer(middleware::map_response(async |mut response: Response| {
            // Their names have hashes of their content.
            if response.status().is_success() {
                response.headers_mut().insert(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=31536000, immutable"),
                );
            }
            response
        }));
    let index = ServeFile::new(config.ui_dir.join("index.html"));
    let page = service_fn(move |request: Request| {
        let index = index.clone();
        async move {
            let name = request.uri().path().rsplit('/').next().unwrap_or_default();
            Ok::<_, Infallible>(if name.contains('.') {
                StatusCode::NOT_FOUND.into_response()
            } else {
                index.oneshot(request).await?.map(Body::new)
            })
        }
    });
    let pages = Router::new()
        .fallback_service(ServeDir::new(&config.ui_dir).fallback(page))
        .layer(middleware::map_response(async |mut response: Response| {
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            response
        }));
    Router::new()
        .nest("/assets", assets)
        .fallback_service(pages)
}

/// A header the UI sends with changes. Browsers let no other site send it,
/// so a request with it is not forged (with `SameSite` cookies, twice over).
pub const REQUEST_HEADER: &str = "x-kvittert-request";

async fn require_own_request(request: Request, next: Next) -> Response {
    let safe = matches!(*request.method(), Method::GET | Method::HEAD);
    if safe || request.headers().contains_key(REQUEST_HEADER) {
        next.run(request).await
    } else {
        Error::Forbidden("forged_request").into_response()
    }
}

/// Bounds how long a request takes to read and answer.
async fn time_out(request: Request, next: Next) -> Response {
    // A photo of a receipt takes a while from a phone with a poor connection.
    let uploads = request.method() == Method::POST
        && request
            .extensions()
            .get::<MatchedPath>()
            .is_some_and(|route| {
                route
                    .as_str()
                    .ends_with("/organizations/{organization}/receipts")
            });
    let most = Duration::from_secs(if uploads { 15 * 60 } else { 60 });
    match tokio::time::timeout(most, next.run(request)).await {
        Ok(response) => response,
        Err(_) => Error::TimedOut.into_response(),
    }
}

/// Answers are not kept.
async fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    // Receipts have one of their own.
    headers
        .entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(
            "default-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; \
             frame-ancestors 'none'",
        ));
    for (name, value) in [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (HeaderName::from_static("x-robots-tag"), "noindex"),
        (header::REFERRER_POLICY, "same-origin"),
        (
            HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}
