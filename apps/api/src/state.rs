//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! `AppState`: the shared handles every handler receives.

use std::sync::Arc;

use sqlx::PgPool;

use crate::{
    boundary::{email_notifier::EmailNotifier, realtime::Hub},
    config::Config,
};

/// Shared application state: database pool, realtime hub, mailer and config.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub hub: Hub,
    pub mailer: EmailNotifier,
    pub cfg: Arc<Config>,
}

impl AppState {
    pub fn new(db: PgPool, hub: Hub, mailer: EmailNotifier, cfg: Config) -> Self {
        Self {
            db,
            hub,
            mailer,
            cfg: Arc::new(cfg),
        }
    }
}
