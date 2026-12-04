//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Smoke test: the whole router can be built. Axum panics at start-up when two
//! modules register the same route, so this catches duplicate or overlapping
//! routes in `boundary/http/mod.rs` without needing a database.

use shiftdeck_api::{
    app,
    boundary::{email_notifier::EmailNotifier, realtime::Hub},
    config::Config,
    state::AppState,
};
use sqlx::postgres::PgPoolOptions;

#[tokio::test]
async fn app_router_builds_without_overlapping_routes() {
    let cfg = Config::for_tests();
    // A lazy pool never connects, so no database is needed.
    let db = PgPoolOptions::new()
        .connect_lazy("postgres://shiftdeck:shiftdeck@localhost/shiftdeck")
        .expect("valid database URL");
    let state = AppState::new(db, Hub::new(), EmailNotifier::from_config(&cfg), cfg);
    let _router = app(state);
}
