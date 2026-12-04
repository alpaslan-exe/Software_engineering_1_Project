//! Owner: P3 Worker self-service & swaps (Yaseen). Route stub from the P4 skeleton; P3 fills it in.
//!
//! Endpoints (ARCHITECTURE §5): GET /api/swaps/candidates, GET/POST /api/swaps, PATCH /api/swaps/:id

use axum::Router;

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
}
