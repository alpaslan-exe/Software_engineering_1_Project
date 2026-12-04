//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! API entry point: read config, open the pool, run migrations, serve.

use std::process::ExitCode;

use shiftdeck_api::{
    app,
    boundary::{email_notifier::EmailNotifier, realtime::Hub},
    config::Config,
    state::AppState,
    MIGRATOR,
};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!("{err}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let cfg = Config::from_env()?;
    let db = PgPoolOptions::new()
        .max_connections(10)
        .connect(&cfg.database_url)
        .await
        .map_err(|e| format!("database connection failed: {e}"))?;
    MIGRATOR
        .run(&db)
        .await
        .map_err(|e| format!("migrations failed: {e}"))?;

    let mailer = EmailNotifier::from_config(&cfg);
    let bind_addr = cfg.bind_addr.clone();
    let state = AppState::new(db, Hub::new(), mailer, cfg);
    // Background jobs (P1: nightly auto-close, every-minute missed marker) are
    // spawned here with `state.clone()` once they land.

    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .map_err(|e| format!("cannot bind {bind_addr}: {e}"))?;
    tracing::info!("ShiftDeck API listening on {bind_addr}");
    axum::serve(listener, app(state))
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|e| format!("server error: {e}"))
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
