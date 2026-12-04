//! Owner: P2 Scheduling (Jimmie). Route stub from the P4 skeleton; P2 fills it in.
//!
//! Endpoints (ARCHITECTURE §5): GET /api/stations

use axum::Router;

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
}
