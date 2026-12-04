//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! User Admin, worker-record half (UC-22, UC-23; FR-1.9, 1.9.1, 1.10, FR-5.2).
//!
//! - `GET /api/workers?active=true|false` (Supervisor, Manager)
//! - `POST /api/workers` `{firstName, lastName, email, badgeId, hourCap}` → 201
//!   (Manager); 409 BADGE_TAKEN
//! - `PATCH /api/workers/:id` any of the above + `active` (Manager);
//!   `hourCap: null` clears the cap

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, patch},
    Json, Router,
};
use serde::Deserialize;

use crate::{
    boundary::http::extract::{double_option, ApiJson, CurrentUser, Role},
    control::account_controller::{AccountController, WorkerPatch},
    entity::worker::{NewWorker, WorkerView},
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/workers", get(list).post(create))
        .route("/workers/:id", patch(update))
}

#[derive(Deserialize)]
struct ListQuery {
    active: Option<bool>,
}

async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Vec<WorkerView>>> {
    user.require(&[Role::Supervisor, Role::Manager])?;
    Ok(Json(
        AccountController::list_workers(&state.db, q.active).await?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateBody {
    first_name: String,
    last_name: String,
    email: String,
    badge_id: String,
    hour_cap: Option<i32>,
}

async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<CreateBody>,
) -> AppResult<(StatusCode, Json<WorkerView>)> {
    user.require(&[Role::Manager])?;
    let worker = AccountController::create_worker(
        &state.db,
        NewWorker {
            first_name: body.first_name,
            last_name: body.last_name,
            email: body.email,
            badge_id: body.badge_id,
            hour_cap: body.hour_cap,
        },
    )
    .await?;
    Ok((StatusCode::CREATED, Json(worker)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateBody {
    first_name: Option<String>,
    last_name: Option<String>,
    email: Option<String>,
    badge_id: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    hour_cap: Option<Option<i32>>,
    active: Option<bool>,
}

async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    ApiJson(body): ApiJson<UpdateBody>,
) -> AppResult<Json<WorkerView>> {
    user.require(&[Role::Manager])?;
    let patch = WorkerPatch {
        first_name: body.first_name,
        last_name: body.last_name,
        email: body.email,
        badge_id: body.badge_id,
        hour_cap: body.hour_cap,
        active: body.active,
    };
    Ok(Json(
        AccountController::update_worker(&state.db, id, patch).await?,
    ))
}
