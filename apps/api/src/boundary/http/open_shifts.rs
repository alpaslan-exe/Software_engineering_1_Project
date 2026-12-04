//! Owner: P3 Worker self-service & swaps (Yaseen). Route stub from the P4 skeleton; P3 fills it in.
//!
//! Endpoints (ARCHITECTURE §5): GET /api/schedule/open-shifts, POST /api/schedule/open-shifts/:id/claim

use axum::Router;

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
}
