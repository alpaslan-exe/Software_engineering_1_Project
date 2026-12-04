//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! User Admin, accounts half (UC-22, FR-1.5–1.7). Manager only.
//!
//! - `GET /api/accounts` → `[{id, username, role, active, workerId}]`
//! - `POST /api/accounts` `{username, password, role}` → 201 account;
//!   409 USERNAME_TAKEN, 422 VALIDATION
//! - `PATCH /api/accounts/:id` `{active?, workerId?}` (`workerId: null` unlinks)
//!   → 200 account; 409 WORKER_ALREADY_LINKED

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, patch},
    Json, Router,
};
use serde::Deserialize;

use crate::{
    boundary::http::extract::{double_option, ApiJson, CurrentUser, Role},
    control::account_controller::AccountController,
    entity::employee::AccountView,
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/accounts", get(list).post(create))
        .route("/accounts/:id", patch(update))
}

async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<Json<Vec<AccountView>>> {
    user.require(&[Role::Manager])?;
    Ok(Json(AccountController::list_accounts(&state.db).await?))
}

#[derive(Deserialize)]
struct CreateBody {
    username: String,
    password: String,
    role: String,
}

async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<CreateBody>,
) -> AppResult<(StatusCode, Json<AccountView>)> {
    user.require(&[Role::Manager])?;
    let account =
        AccountController::create_account(&state.db, &body.username, &body.password, &body.role)
            .await?;
    Ok((StatusCode::CREATED, Json(account)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateBody {
    active: Option<bool>,
    #[serde(default, deserialize_with = "double_option")]
    worker_id: Option<Option<i64>>,
}

async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    ApiJson(body): ApiJson<UpdateBody>,
) -> AppResult<Json<AccountView>> {
    user.require(&[Role::Manager])?;
    let account =
        AccountController::update_account(&state.db, user.user_id, id, body.active, body.worker_id)
            .await?;
    Ok(Json(account))
}
