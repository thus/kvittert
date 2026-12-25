//! The connection to the database as the server starts.

use std::{io::ErrorKind, time::Duration};

use anyhow::{Context, Result, anyhow};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use tokio::time::Instant;

/// How long the server waits for the database as it starts before it gives
/// up, so that a database that never comes, such as one whose host is
/// misspelled, ends in an error rather than in waiting forever.
pub const STARTUP_PATIENCE: Duration = Duration::from_mins(5);

/// Connects to the database, waiting for it while that may be passing:
/// while its host cannot be resolved or reached, refuses connections, or
/// is starting, as when both start at once and under Docker, where a host
/// name resolves only once its container runs. Other errors, such as a
/// wrong password, are final at once; any is after `patience`.
pub async fn connect(url: &str, max_connections: u32, patience: Duration) -> Result<PgPool> {
    let options: PgConnectOptions = url.parse().context("KVITTERT_DATABASE_URL is not valid")?;
    let deadline = Instant::now() + patience;
    let mut delay = Duration::from_millis(500);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let attempt = PgPoolOptions::new()
            .max_connections(max_connections)
            .acquire_timeout(left.min(Duration::from_secs(10)))
            .connect_with(options.clone());
        let error = match tokio::time::timeout(left, attempt).await {
            Ok(Ok(db)) => return Ok(db),
            Ok(Err(error)) => error,
            Err(_) => sqlx::Error::PoolTimedOut,
        };
        if !passing(&error, &options).await {
            return Err(error).context("cannot connect to the database");
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(anyhow!(error)).context(format!(
                "cannot connect to the database: gave up after {} seconds; is the host in \
                 KVITTERT_DATABASE_URL right?",
                patience.as_secs()
            ));
        }
        tracing::warn!("cannot connect to the database yet, trying again: {error}");
        tokio::time::sleep(delay.min(left)).await;
        delay = (delay * 2).min(Duration::from_secs(10));
    }
}

/// Whether `error` may pass if the server waits.
async fn passing(error: &sqlx::Error, options: &PgConnectOptions) -> bool {
    match error {
        // Connections refused until the pool's timeout, or one that hangs.
        sqlx::Error::PoolTimedOut => true,
        // The database starting up, or shutting down to restart.
        sqlx::Error::Database(error) => error
            .code()
            .is_some_and(|code| matches!(&*code, "57P03" | "57P01")),
        sqlx::Error::Io(error) => match error.kind() {
            ErrorKind::ConnectionRefused
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::TimedOut
            | ErrorKind::HostUnreachable
            | ErrorKind::NetworkUnreachable
            | ErrorKind::NotConnected
            | ErrorKind::UnexpectedEof => true,
            // A name that does not resolve fails in no kind of its own.
            _ => !resolves(options).await,
        },
        _ => false,
    }
}

async fn resolves(options: &PgConnectOptions) -> bool {
    let host = options.get_host();
    // A Unix socket's directory.
    host.starts_with('/')
        || tokio::net::lookup_host((host, options.get_port()))
            .await
            .is_ok_and(|mut addresses| addresses.next().is_some())
}
