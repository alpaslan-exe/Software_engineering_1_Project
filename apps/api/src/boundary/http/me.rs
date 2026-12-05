//! Author: Yaseen (P3 Worker self-service & swaps)
//! HTTP boundary: Worker Home and My Schedule (IR-1.13, IR-1.2). FR-3.1, FR-1.12.
//! GET /api/me/home, GET /api/me/schedule. (GET /api/me itself belongs to P4.)
//!
//! `CurrentWorker` (Alp's `http/extract.rs`) answers 403 NOT_LINKED itself (FR-1.12).
//! Paths have no `/api` prefix: `lib.rs` nests every module's routes under `/api`.

use axum::{extract::State, routing::get, Json, Router};
use chrono::Utc;

use crate::boundary::http::extract::CurrentWorker;
use crate::control::shift_claim_controller::{HomeView, ScheduleItem, ShiftClaimController};
use crate::error::AppError;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/me/home", get(home))
        .route("/me/schedule", get(schedule))
}

async fn home(
    State(state): State<AppState>,
    worker: CurrentWorker,
) -> Result<Json<HomeView>, AppError> {
    ShiftClaimController::home(&state.db, worker.worker_id, Utc::now())
        .await
        .map(Json)
}

async fn schedule(
    State(state): State<AppState>,
    worker: CurrentWorker,
) -> Result<Json<Vec<ScheduleItem>>, AppError> {
    ShiftClaimController::my_schedule(&state.db, worker.worker_id, Utc::now())
        .await
        .map(Json)
}
