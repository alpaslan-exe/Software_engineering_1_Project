//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Timesheets boundary (IR-1.8; UC-20, UC-21).
//!
//! - `GET /api/timesheets?workerId&from&to` (Supervisor, Manager) →
//!   `{worker, shifts: [{id, date, stationName, clockIn, clockOut, durationMinutes, flags}], totalMinutes}`
//! - `GET /api/timesheets/export.csv?from&to&workerIds=1,2` (Manager) → `text/csv`
//!   with `worker_name,badge_id,date,station,clock_in,clock_out,duration,flags`
//!
//! Dates are `YYYY-MM-DD` in the organization's time zone, both ends included.
//! 422 END_BEFORE_START when `to` is before `from`.

use axum::{
    extract::{Query, State},
    http::header,
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use chrono::NaiveDate;
use serde::Deserialize;

use crate::{
    boundary::http::extract::{CurrentUser, Role},
    control::timesheet_controller::{Timesheet, TimesheetController},
    error::{AppError, AppResult},
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/timesheets", get(timesheet))
        .route("/timesheets/export.csv", get(export_csv))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TimesheetQuery {
    worker_id: Option<i64>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

async fn timesheet(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<TimesheetQuery>,
) -> AppResult<Json<Timesheet>> {
    user.require(&[Role::Supervisor, Role::Manager])?;
    let worker_id = q
        .worker_id
        .ok_or_else(|| AppError::unprocessable("VALIDATION", "Choose a worker."))?;
    let (from, to) = range(q.from, q.to)?;
    let sheet =
        TimesheetController::get_timesheet(&state.db, worker_id, from, to, state.cfg.org_tz)
            .await?;
    Ok(Json(sheet))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportQuery {
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    /// Comma-separated worker IDs; empty or missing = every worker.
    worker_ids: Option<String>,
}

/// FR-6.4: Managers only.
async fn export_csv(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ExportQuery>,
) -> AppResult<impl IntoResponse> {
    user.require(&[Role::Manager])?;
    let (from, to) = range(q.from, q.to)?;
    let ids = parse_ids(q.worker_ids.as_deref())?;
    let csv =
        TimesheetController::export_csv(&state.db, ids.as_deref(), from, to, state.cfg.org_tz)
            .await?;
    let filename = format!("attachment; filename=\"timesheets_{from}_{to}.csv\"");
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, filename),
        ],
        csv,
    ))
}

fn range(from: Option<NaiveDate>, to: Option<NaiveDate>) -> AppResult<(NaiveDate, NaiveDate)> {
    match (from, to) {
        (Some(f), Some(t)) => Ok((f, t)),
        _ => Err(AppError::unprocessable(
            "VALIDATION",
            "Choose a start and an end date.",
        )),
    }
}

fn parse_ids(raw: Option<&str>) -> AppResult<Option<Vec<i64>>> {
    let Some(raw) = raw.map(str::trim).filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    raw.split(',')
        .map(|id| id.trim().parse::<i64>())
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
        .map_err(|_| {
            AppError::unprocessable(
                "VALIDATION",
                "workerIds must be numbers separated by commas.",
            )
        })
}
