//! Author: Yaseen (P3 Worker self-service & swaps)
//! HTTP boundary: Open Shifts (IR-1.3). FR-3.2, FR-3.3.
//! GET /api/schedule/open-shifts, POST /api/schedule/open-shifts/:id/claim.

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde_json::{json, Value};

use crate::boundary::http::extract::CurrentWorker;
use crate::control::p3_glue as glue;
use crate::control::shift_claim_controller::{OpenShiftItem, ShiftClaimController};
use crate::error::AppError;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/schedule/open-shifts", get(list))
        .route("/schedule/open-shifts/:id/claim", post(claim))
}

async fn list(
    State(state): State<AppState>,
    _worker: CurrentWorker,
) -> Result<Json<Vec<OpenShiftItem>>, AppError> {
    ShiftClaimController::open_shifts(&state.db, Utc::now())
        .await
        .map(Json)
}

/// 200 `{ shift }`. Errors: 409 ALREADY_CLAIMED, OVERLAP, OVER_HOUR_CAP (and SHIFT_NOT_OPEN).
async fn claim(
    State(state): State<AppState>,
    worker: CurrentWorker,
    Path(id): Path<i64>,
) -> Result<Json<Value>, AppError> {
    let (shift, fx) =
        ShiftClaimController::claim(&state.db, worker.worker_id, id, Utc::now()).await?;
    glue::apply(&state, fx); // after commit
    Ok(Json(json!({ "shift": shift })))
}
