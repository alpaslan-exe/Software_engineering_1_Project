//! Author: Yaseen (P3 Worker self-service & swaps)
//! HTTP boundary: swaps (IR-1.4, IR-1.5). FR-4.1 to FR-4.5.
//! GET /api/swaps/candidates, GET /api/swaps, POST /api/swaps, PATCH /api/swaps/:id.
//!
//! Extractors come from Alp's `http/extract.rs`: `CurrentUser { user_id, role, worker_id }`,
//! `user.require(&[Role::..])` (403 NOT_AUTHORIZED), `CurrentWorker.worker_id` (403 NOT_LINKED),
//! and `ApiJson` (400 BAD_REQUEST in our error shape).

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, patch},
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::boundary::http::extract::{ApiJson, CurrentUser, CurrentWorker, Role};
use crate::control::p3_glue::{self as glue, unprocessable};
use crate::control::swap_controller::{Candidate, SwapController};
use crate::entity::swap_request::SwapView;
use crate::error::AppError;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/swaps/candidates", get(candidates))
        .route("/swaps", get(list).post(create))
        .route("/swaps/:id", patch(decide))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CandidatesQuery {
    offered_shift_id: i64,
}

async fn candidates(
    State(state): State<AppState>,
    worker: CurrentWorker,
    Query(q): Query<CandidatesQuery>,
) -> Result<Json<Vec<Candidate>>, AppError> {
    SwapController::candidates(&state.db, worker.worker_id, q.offered_shift_id, Utc::now())
        .await
        .map(Json)
}

#[derive(Deserialize)]
struct ListQuery {
    state: Option<String>,
}

/// Worker: `{ outgoing, incoming }` (own swaps). Supervisor: `[swap]` for `?state=accepted` (the queue).
async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ListQuery>,
) -> Result<Json<Value>, AppError> {
    user.require(&[Role::Worker, Role::Supervisor])?;
    if user.role == Role::Supervisor {
        if q.state.as_deref().unwrap_or("accepted") != "accepted" {
            return Err(unprocessable(
                "VALIDATION",
                "Supervisors can only list swaps with state=accepted.",
                None,
            ));
        }
        let queue = SwapController::queue(&state.db).await?;
        return Ok(Json(json!(queue)));
    }
    let worker_id = user.worker_id.ok_or_else(glue::not_linked)?;
    let (outgoing, incoming) = SwapController::list_for_worker(&state.db, worker_id).await?;
    Ok(Json(json!({ "outgoing": outgoing, "incoming": incoming })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateBody {
    offered_shift_id: i64,
    wanted_shift_id: i64,
}

/// 201 with the new `pending` swap; emails the counterpart.
async fn create(
    State(state): State<AppState>,
    worker: CurrentWorker,
    ApiJson(b): ApiJson<CreateBody>,
) -> Result<(StatusCode, Json<SwapView>), AppError> {
    let (view, fx) = SwapController::request(
        &state.db,
        worker.worker_id,
        b.offered_shift_id,
        b.wanted_shift_id,
        Utc::now(),
    )
    .await?;
    glue::apply(&state, fx); // after commit
    Ok((StatusCode::CREATED, Json(view)))
}

#[derive(Deserialize)]
struct DecideBody {
    action: String,
}

/// `{ action }`: accept / decline / cancel (worker) or approve / deny (supervisor). 200 with the swap.
/// An approve that breaks the cap/overlap rule ends as `denied` with `denyReason` (FR-4.3.1).
async fn decide(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<DecideBody>,
) -> Result<Json<SwapView>, AppError> {
    let now = Utc::now();
    let (view, fx) = match b.action.as_str() {
        "accept" | "decline" | "cancel" => {
            user.require(&[Role::Worker])?;
            let wid = user.worker_id.ok_or_else(glue::not_linked)?;
            match b.action.as_str() {
                "accept" => SwapController::accept(&state.db, wid, id, now).await?,
                "decline" => SwapController::decline(&state.db, wid, id, now).await?,
                _ => SwapController::cancel(&state.db, wid, id, now).await?,
            }
        }
        "approve" | "deny" => {
            user.require(&[Role::Supervisor])?;
            if b.action == "approve" {
                SwapController::approve(&state.db, user.user_id, id, now).await?
            } else {
                SwapController::deny(&state.db, user.user_id, id, now).await?
            }
        }
        _ => {
            return Err(glue::bad_request(
                "action must be accept, decline, cancel, approve or deny",
            ))
        }
    };
    glue::apply(&state, fx); // after commit
    Ok(Json(view))
}
