//! Author: Alpaslan Arslan (P4 Accounts, platform & time off). Stub; filled in by feat/p4 PRs.
//!
//! Endpoints (ARCHITECTURE §5): POST /api/sim/tick (dev only, C3; Tier B)

use axum::Router;

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
}
