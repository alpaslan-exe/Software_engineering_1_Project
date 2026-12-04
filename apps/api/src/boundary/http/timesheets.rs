//! Owner: P1 Clock & Roster (Daniel). Route stub from the P4 skeleton; P1 fills it in.
//!
//! Endpoints (ARCHITECTURE §5): GET /api/timesheets, GET /api/timesheets/export.csv

use axum::Router;

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
}
