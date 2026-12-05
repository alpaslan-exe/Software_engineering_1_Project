//! Author: Yaseen (P3 Worker self-service & swaps)
//! HTTP boundary: Availability (IR-1.11). FR-3.6, FR-3.6.1.
//! GET /api/me/availability, PUT /api/me/availability (replaces all windows).

use axum::{extract::State, routing::get, Json, Router};

use crate::boundary::http::extract::{ApiJson, CurrentWorker};
use crate::control::availability_controller::AvailabilityController;
use crate::entity::availability::{Availability, AvailabilityInput};
use crate::error::AppError;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/me/availability", get(list).put(replace))
}

async fn list(
    State(state): State<AppState>,
    worker: CurrentWorker,
) -> Result<Json<Vec<Availability>>, AppError> {
    AvailabilityController::get(&state.db, worker.worker_id)
        .await
        .map(Json)
}

async fn replace(
    State(state): State<AppState>,
    worker: CurrentWorker,
    ApiJson(items): ApiJson<Vec<AvailabilityInput>>,
) -> Result<Json<Vec<Availability>>, AppError> {
    AvailabilityController::replace(&state.db, worker.worker_id, items)
        .await
        .map(Json)
}
