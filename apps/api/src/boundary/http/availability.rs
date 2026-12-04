//! Owner: P3 Worker self-service & swaps (Yaseen). Route stub from the P4 skeleton; P3 fills it in.
//!
//! Endpoints (ARCHITECTURE §5): GET/PUT /api/me/availability

use axum::Router;

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
}
