//! Owner: P2 Scheduling (Jimmie). Route stub from the P4 skeleton; P2 fills it in.
//!
//! Endpoints (ARCHITECTURE §5): GET/POST /api/demand-templates, GET/PUT /api/demand-templates/:id

use axum::Router;

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
}
