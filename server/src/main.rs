use std::{env, io::IsTerminal, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use axum::Router;
use hyper::server::conn::http1;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    server::graceful::GracefulShutdown,
    service::TowerToHyperService,
};
use kvittert::{
    AppState, MIGRATOR, clean_up, config::Config, db, forget_operators, invite_administrator,
    router,
};
use sqlx::PgPool;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    signal::unix::{SignalKind, signal},
};
use tracing_subscriber::EnvFilter;

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[tokio::main]
async fn main() -> Result<()> {
    // For the image, which has no shell: `kvittert health`.
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["health"] => return health().await,
        ["invite-administrator", organization, name] => return invite(organization, name).await,
        _ => bail!("not a command. There are: health, invite-administrator ORGANIZATION NAME"),
    }
    tracing_subscriber::fmt()
        .with_ansi(std::io::stdout().is_terminal())
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    let config = Config::from_env()?;
    // From the start, as the wait for the database may be long.
    let mut stop = Box::pin(stop_signal()?);
    let (db, listener) = tokio::select! {
        ready = prepare(&config) => ready?,
        () = &mut stop => return Ok(()),
    };
    forget_operators(&db, &config.operator_emails)
        .await
        .context("cannot end the rights of emails no longer configured")?;
    let (address, url) = (config.listen, config.public_url.clone());
    let state = AppState::new(db.clone(), config)?;
    tracing::info!(%address, %url, "listening");
    tokio::spawn(clean_up(db));
    serve(listener, router(state), stop).await;
    Ok(())
}

/// How long a client may take to send a request's headers.
const HEADERS_IN: Duration = Duration::from_secs(30);

/// Serves HTTP/1 until `stop`, then until every connection is done.
async fn serve(listener: TcpListener, app: Router, stop: impl Future<Output = ()>) {
    let mut http = http1::Builder::new();
    http.timer(TokioTimer::new())
        .header_read_timeout(HEADERS_IN);
    let graceful = GracefulShutdown::new();
    let mut stop = std::pin::pin!(stop);
    loop {
        let stream = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => stream,
                Err(error) => {
                    accept_failed(&error).await;
                    continue;
                }
            },
            () = &mut stop => break,
        };
        let service = TowerToHyperService::new(app.clone());
        let connection = http.serve_connection(TokioIo::new(stream), service);
        let connection = graceful.watch(connection);
        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::debug!("a connection failed: {error}");
            }
        });
    }
    drop(listener);
    graceful.shutdown().await;
}

/// As `axum::serve`: past an error of one connection, but waits a while
/// after any other, such as one of too many open files.
async fn accept_failed(error: &std::io::Error) {
    use std::io::ErrorKind;
    if matches!(
        error.kind(),
        ErrorKind::ConnectionRefused | ErrorKind::ConnectionAborted | ErrorKind::ConnectionReset
    ) {
        return;
    }
    tracing::error!("cannot accept a connection: {error}");
    tokio::time::sleep(Duration::from_secs(1)).await;
}

/// Connects to the database, migrates it and starts to listen.
async fn prepare(config: &Config) -> Result<(PgPool, TcpListener)> {
    let db = db::connect(
        &config.database_url.0,
        config.database_max_connections,
        db::STARTUP_PATIENCE,
    )
    .await?;
    MIGRATOR
        .run(&db)
        .await
        .context("cannot migrate the database")?;
    let listener = TcpListener::bind(config.listen)
        .await
        .with_context(|| format!("cannot listen on {}", config.listen))?;
    Ok((db, listener))
}

/// Listens for the signals to stop at once, and gives what waits for one.
fn stop_signal() -> Result<impl Future<Output = ()> + Send + 'static> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
        tracing::info!("shutting down");
    })
}

/// Beside the server that runs, which has migrated the database.
async fn invite(organization: &str, name: &str) -> Result<()> {
    let config = Config::from_env()?;
    let db = db::connect(&config.database_url.0, 1, Duration::from_secs(10)).await?;
    let told = invite_administrator(&db, &config.public_url, organization, name).await?;
    println!("{told}");
    Ok(())
}

async fn health() -> Result<()> {
    let port = env::var("KVITTERT_LISTEN")
        .ok()
        .and_then(|listen| listen.rsplit_once(':')?.1.parse::<u16>().ok())
        .unwrap_or(8080);
    let check = async {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
        stream
            .write_all(b"GET /readyz HTTP/1.0\r\nHost: localhost\r\n\r\n")
            .await?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await?;
        ensure!(
            answer
                .lines()
                .next()
                .is_some_and(|line| line.contains("200")),
            "not ready"
        );
        Ok(())
    };
    tokio::time::timeout(Duration::from_secs(5), check).await?
}
