//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Clock Kiosk boundary (IR-1.1, UC-02, UC-03). Kiosk calls carry the kiosk's
//! own key in `X-Kiosk-Key` instead of a session (NFR-4.5).
//!
//! - `GET /api/kiosk/me` → `{kioskId, stationId, stationCode, stationName}`; 401 INVALID_KIOSK_KEY
//! - `POST /api/kiosk/badge-tap` `{badgeId, stationId}` →
//!   `{action, firstName, minutesLate, durationMinutes, shiftId}`;
//!   401 INVALID_KIOSK_KEY, 403 KIOSK_STATION_MISMATCH, 404 UNKNOWN_BADGE

use axum::{
    extract::State,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;

use crate::{
    boundary::{
        http::extract::{ApiJson, KioskAuth},
        realtime::{Event, Room},
    },
    control::clock_controller::{ClockController, TapResponse, TapResult},
    entity::{kiosk::KioskView, shift::Shift, station::Station, worker::Worker},
    error::{AppError, AppResult},
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/kiosk/me", get(me))
        .route("/kiosk/badge-tap", post(badge_tap))
}

/// `GET /api/kiosk/me`: which kiosk and station this key belongs to.
async fn me(State(state): State<AppState>, kiosk: KioskAuth) -> AppResult<Json<KioskView>> {
    KioskView::find(&state.db, kiosk.kiosk_id)
        .await?
        .map(Json)
        .ok_or_else(AppError::internal)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TapBody {
    badge_id: String,
    station_id: i64,
}

/// `POST /api/kiosk/badge-tap`: `ClockKioskUI.tapBadge()` → `ClockController.handleBadgeTap()`.
async fn badge_tap(
    State(state): State<AppState>,
    kiosk: KioskAuth,
    ApiJson(body): ApiJson<TapBody>,
) -> AppResult<Json<TapResponse>> {
    let result = ClockController::handle_badge_tap(
        &state.db,
        &kiosk,
        &body.badge_id,
        body.station_id,
        Utc::now(),
    )
    .await?;
    publish_tap(&state, &result).await;
    Ok(Json(result.response))
}

/// Pushes the tap to the Live Roster (`floor:global`) after the commit.
async fn publish_tap(state: &AppState, result: &TapResult) {
    if let Some(closed) = &result.auto_closed {
        publish_clocked_out(state, closed);
    }
    if result.response.action == "clock_out" {
        publish_clocked_out(state, &result.shift);
    } else {
        publish_clocked_in(state, &result.worker, &result.shift).await;
    }
}

pub(crate) fn publish_clocked_out(state: &AppState, shift: &Shift) {
    state.hub.publish(
        Room::FloorGlobal,
        Event::new(
            "shift.clocked_out",
            json!({
                "shiftId": shift.id,
                "workerId": shift.worker_id,
                "closeKind": shift.close_kind,
            }),
        ),
    );
}

async fn publish_clocked_in(state: &AppState, worker: &Worker, shift: &Shift) {
    let station_name = Station::find_by_id(&state.db, shift.station_id)
        .await
        .ok()
        .flatten()
        .map(|s| s.name)
        .unwrap_or_default();
    state.hub.publish(
        Room::FloorGlobal,
        Event::new(
            "shift.clocked_in",
            json!({
                "shiftId": shift.id,
                "workerId": worker.id,
                "firstName": worker.first_name,
                "lastName": worker.last_name,
                "stationId": shift.station_id,
                "stationName": station_name,
                "clockIn": shift.clock_in,
            }),
        ),
    );
}
