//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! «boundary» HTTP: merges every module's `routes()` under `/api`.
//!
//! Shared file (ARCHITECTURE §8): additive edits only, one line per module,
//! reviewed by P4. Paths inside each module are relative to `/api`.

pub mod extract;

// P4 Accounts, platform & time off
pub mod accounts;
pub mod auth;
pub mod sim;
pub mod time_off;
pub mod workers;
// P1 Clock & Roster
pub mod kiosk;
pub mod roster;
pub mod timesheets;
// P2 Scheduling
pub mod schedule;
pub mod stations;
pub mod templates;
// P3 Worker self-service & swaps
pub mod availability;
pub mod me;
pub mod open_shifts;
pub mod swaps;

use axum::Router;

use crate::state::AppState;

/// Every API route, relative to `/api`.
pub fn router() -> Router<AppState> {
    Router::new()
        .merge(auth::routes())
        .merge(accounts::routes())
        .merge(workers::routes())
        .merge(time_off::routes())
        .merge(sim::routes())
        .merge(crate::boundary::realtime::routes())
        .merge(kiosk::routes())
        .merge(roster::routes())
        .merge(timesheets::routes())
        .merge(stations::routes())
        .merge(templates::routes())
        .merge(schedule::routes())
        .merge(me::routes())
        .merge(open_shifts::routes())
        .merge(availability::routes())
        .merge(swaps::routes())
}
