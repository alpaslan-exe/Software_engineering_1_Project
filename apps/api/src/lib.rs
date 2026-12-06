//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! ShiftDeck API. The crate is organized by EBC stereotype (Step 3 brief 3.1.2):
//! `boundary` (HTTP, realtime, email), `control` (one file per control class)
//! and `entity` (one file per entity). Tests build the app with [`app`].

pub mod boundary;
pub mod config;
pub mod control;
pub mod entity;
pub mod error;
pub mod jobs;
pub mod state;

use axum::Router;
use sqlx::migrate::Migrator;

use crate::{error::AppError, state::AppState};

/// Every migration in `apps/api/migrations`, applied on start-up.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// The whole HTTP application: every route under `/api`, JSON 404 elsewhere.
pub fn app(state: AppState) -> Router {
    Router::new()
        .nest("/api", boundary::http::router())
        .fallback(|| async { AppError::not_found("NOT_FOUND", "Not found") })
        .with_state(state)
}
