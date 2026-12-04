//! Owner: P2 Scheduling (Jimmie). Route stub from the P4 skeleton; P2 fills it in.
//!
//! Endpoints (ARCHITECTURE §5): POST/GET /api/schedule/runs, GET /api/schedule/runs/:id, PATCH /api/schedule/runs/:runId/shifts/:shiftId, POST /api/schedule/runs/:id/publish

use axum::Router;

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
}
