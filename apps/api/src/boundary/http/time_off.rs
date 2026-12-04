//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! Time Off and the Supervisor Queue's time-off panel (UC-11, UC-12;
//! FR-3.4, 3.4.1, 3.5, 3.5.1, 3.8).
//!
//! - `GET /api/time-off`: Worker → own requests; Supervisor → `?state=pending`
//! - `POST /api/time-off` `{startDate, endDate, reason}` (Worker) → 201;
//!   422 END_BEFORE_START
//! - `PATCH /api/time-off/:id` `{action}`: `cancel` (Worker, own) or
//!   `approve` / `deny` (Supervisor) → `{request, reopenedShiftIds}`;
//!   409 STATE_CONFLICT. Decisions email the worker.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, patch},
    Json, Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    boundary::{
        email_notifier::Email,
        http::extract::{ApiJson, CurrentUser, Role, NOT_LINKED_MESSAGE},
        realtime::{Event, Room},
    },
    control::time_off_controller::{Decision, TimeOffController},
    entity::time_off_request::TimeOffRequest,
    error::{AppError, AppResult},
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/time-off", get(list).post(submit))
        .route("/time-off/:id", patch(update))
}

/// The worker record of a Worker-role caller (403 NOT_LINKED when unlinked).
fn worker_of(user: &CurrentUser) -> AppResult<i64> {
    user.require(&[Role::Worker])?;
    user.worker_id
        .ok_or_else(|| AppError::forbidden("NOT_LINKED", NOT_LINKED_MESSAGE))
}

#[derive(Deserialize)]
struct ListQuery {
    state: Option<String>,
}

async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Vec<TimeOffRequest>>> {
    let requests = match user.role {
        Role::Worker => TimeOffController::list_for_worker(&state.db, worker_of(&user)?).await?,
        Role::Supervisor => TimeOffController::list_by_state(&state.db, q.state.as_deref()).await?,
        Role::Manager => return Err(AppError::not_authorized()),
    };
    Ok(Json(requests))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubmitBody {
    start_date: NaiveDate,
    end_date: NaiveDate,
    #[serde(default)]
    reason: String,
}

async fn submit(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<SubmitBody>,
) -> AppResult<(StatusCode, Json<TimeOffRequest>)> {
    let worker_id = worker_of(&user)?;
    let request = TimeOffController::submit(
        &state.db,
        worker_id,
        body.start_date,
        body.end_date,
        &body.reason,
        Utc::now(),
    )
    .await?;
    publish_changed(&state, request.id, Some(user.user_id));
    Ok((StatusCode::CREATED, Json(request)))
}

#[derive(Deserialize)]
struct UpdateBody {
    action: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateResponse {
    request: TimeOffRequest,
    reopened_shift_ids: Vec<i64>,
}

async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    ApiJson(body): ApiJson<UpdateBody>,
) -> AppResult<Json<UpdateResponse>> {
    let now = Utc::now();
    match body.action.as_str() {
        "cancel" => {
            let worker_id = worker_of(&user)?;
            let request = TimeOffController::cancel(&state.db, worker_id, id, now).await?;
            publish_changed(&state, request.id, Some(user.user_id));
            Ok(Json(UpdateResponse {
                request,
                reopened_shift_ids: vec![],
            }))
        }
        "approve" | "deny" => {
            user.require(&[Role::Supervisor])?;
            let decision = if body.action == "approve" {
                TimeOffController::approve(&state.db, id, user.user_id, now, state.cfg.org_tz)
                    .await?
            } else {
                TimeOffController::deny(&state.db, id, user.user_id, now).await?
            };
            notify_decision(&state, &decision);
            Ok(Json(UpdateResponse {
                request: decision.request,
                reopened_shift_ids: decision.reopened_shift_ids,
            }))
        }
        _ => Err(AppError::bad_request(
            "action must be cancel, approve or deny.",
        )),
    }
}

/// Tells the queue and the worker's own screens to refresh.
fn publish_changed(state: &AppState, request_id: i64, worker_user_id: Option<i64>) {
    state.hub.publish(
        Room::RoleSupervisor,
        Event::new(
            "queue.changed",
            json!({ "kind": "time_off", "id": request_id }),
        ),
    );
    if let Some(uid) = worker_user_id {
        state.hub.publish(
            Room::User(uid),
            Event::new("time_off.updated", json!({ "requestId": request_id })),
        );
    }
}

/// After commit: email the worker (FR-3.5) and push the realtime events.
fn notify_decision(state: &AppState, d: &Decision) {
    state.mailer.send(decision_email(d));
    publish_changed(state, d.request.id, d.worker_user_id);
    if !d.reopened_shift_ids.is_empty() {
        state.hub.publish(
            Room::Schedule,
            Event::new(
                "shifts.reassigned",
                json!({ "shiftIds": d.reopened_shift_ids }),
            ),
        );
        if let Some(uid) = d.worker_user_id {
            state
                .hub
                .publish(Room::User(uid), Event::new("schedule.changed", json!({})));
        }
    }
}

/// The email sent to the worker when a supervisor decides their request.
pub fn decision_email(d: &Decision) -> Email {
    let r = &d.request;
    let range = if r.start_date == r.end_date {
        r.start_date.format("%a %b %-d, %Y").to_string()
    } else {
        format!(
            "{} to {}",
            r.start_date.format("%a %b %-d, %Y"),
            r.end_date.format("%a %b %-d, %Y")
        )
    };
    let verdict = if r.state == "approved" {
        "approved"
    } else {
        "denied"
    };
    let mut body = format!(
        "Hi {},\n\nYour time-off request for {range} was {verdict}.\n",
        r.worker_name
    );
    match (r.state.as_str(), d.reopened_shift_ids.len()) {
        ("approved", 0) => {}
        ("approved", 1) => body.push_str(
            "\nYou had 1 scheduled shift in that range. It is now an open shift that coworkers can claim.\n",
        ),
        ("approved", n) => body.push_str(&format!(
            "\nYou had {n} scheduled shifts in that range. They are now open shifts that coworkers can claim.\n"
        )),
        _ => body.push_str("\nYour schedule has not changed.\n"),
    }
    body.push_str("\nShiftDeck\n");
    Email {
        to: d.worker_email.clone(),
        subject: format!("Time off {verdict}: {range}"),
        body,
    }
}
