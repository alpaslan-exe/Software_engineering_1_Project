//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Live Roster boundary (IR-1.7; UC-14, UC-15).
//!
//! - `GET /api/roster` (Supervisor, Manager) → `{onFloor: [...], counts: {onFloor, openShiftsUnclaimed, missedToday}}`
//! - `POST /api/shifts/:id/force-close` `{reason}` (Supervisor) → the closed shift;
//!   404 NOT_FOUND, 409 SHIFT_NOT_OPEN, 422 REASON_REQUIRED

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;

use crate::{
    boundary::http::{
        extract::{ApiJson, CurrentUser, Role},
        kiosk::publish_clocked_out,
    },
    control::{clock_controller::ClockController, roster_controller::RosterController},
    entity::{
        live_roster::LiveRoster,
        shift::{Shift, ShiftView},
    },
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/roster", get(roster))
        .route("/shifts/:id/force-close", post(force_close))
}

async fn roster(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<LiveRoster>> {
    user.require(&[Role::Supervisor, Role::Manager])?;
    let roster = RosterController::get_roster(&state.db, Utc::now(), state.cfg.org_tz).await?;
    Ok(Json(roster))
}

#[derive(Deserialize)]
struct ForceCloseBody {
    #[serde(default)]
    reason: String,
}

/// FR-2.3: Supervisors only.
async fn force_close(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    ApiJson(body): ApiJson<ForceCloseBody>,
) -> AppResult<Json<ShiftView>> {
    user.require(&[Role::Supervisor])?;
    let view =
        ClockController::force_close(&state.db, id, &body.reason, user.user_id, Utc::now()).await?;
    if let Some(shift) = Shift::find_by_id(&state.db, view.id).await? {
        publish_clocked_out(&state, &shift);
    }
    Ok(Json(view))
}
