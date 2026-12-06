//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! Schedule Builder boundary (IR-1.6; UC-17 Generate, UC-18 Adjust, UC-19 Publish).
//! Manager only.
//!
//! - `POST /api/schedule/runs` `{templateId, weekStart}` → 201 run view; replaces the week's draft.
//!   422 `INVALID_WEEK`, `MISSING_INPUTS` (`details.missing`); 409 `WEEK_ALREADY_PUBLISHED`
//! - `GET /api/schedule/runs?weekStart` → `[{id, templateId, weekStart, state, coveragePct, unfilledCount}]`
//! - `GET /api/schedule/runs/:id` → `{run, shifts, workers}`; 404
//! - `PATCH /api/schedule/runs/:runId/shifts/:shiftId` `{workerId}` (number or null) → run view;
//!   409 `RUN_LOCKED`, `OVERLAP`, `OVER_HOUR_CAP`
//! - `POST /api/schedule/runs/:id/publish` → run view; emails each worker with a shift; 409 `RUN_LOCKED`
//!
//! Every change is announced on the `schedule` room after the commit.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, patch, post},
    Json, Router,
};
use chrono::{NaiveDate, Utc};
use chrono_tz::Tz;
use serde::Deserialize;
use serde_json::json;

use crate::{
    boundary::{
        email_notifier::Email,
        http::extract::{ApiJson, CurrentUser, Role},
        realtime::{Event, Room},
    },
    control::schedule_controller::{RunView, ScheduleController},
    entity::{schedule_run::ScheduleRun, scheduled_shift::ShiftHolder},
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/schedule/runs", post(generate).get(list))
        .route("/schedule/runs/:id", get(view))
        .route("/schedule/runs/:run_id/shifts/:shift_id", patch(reassign))
        .route("/schedule/runs/:id/publish", post(publish))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GenerateBody {
    template_id: i64,
    week_start: NaiveDate,
}

/// UC-17: `ScheduleBuilderUI.generate()` → `ScheduleController.generateDraft()`.
async fn generate(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<GenerateBody>,
) -> AppResult<(StatusCode, Json<RunView>)> {
    user.require(&[Role::Manager])?;
    let view = ScheduleController::generate_draft(
        &state.db,
        body.template_id,
        body.week_start,
        user.user_id,
        state.cfg.org_tz,
    )
    .await?;
    announce(&state, "run.generated", &view.run);
    Ok((StatusCode::CREATED, Json(view)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    week_start: Option<NaiveDate>,
}

async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Vec<ScheduleRun>>> {
    user.require(&[Role::Manager])?;
    Ok(Json(ScheduleRun::list(&state.db, q.week_start).await?))
}

async fn view(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<Json<RunView>> {
    user.require(&[Role::Manager])?;
    Ok(Json(ScheduleController::view(&state.db, id).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReassignBody {
    /// A worker ID (dragged onto a worker) or null (dragged to Unfilled).
    worker_id: Option<i64>,
}

/// UC-18: drag-and-drop in the Schedule Builder.
async fn reassign(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((run_id, shift_id)): Path<(i64, i64)>,
    ApiJson(body): ApiJson<ReassignBody>,
) -> AppResult<Json<RunView>> {
    user.require(&[Role::Manager])?;
    let view =
        ScheduleController::reassign(&state.db, run_id, shift_id, body.worker_id, Utc::now())
            .await?;
    announce(&state, "run.updated", &view.run);
    Ok(Json(view))
}

/// UC-19: publish, then email every worker who holds a shift (one email each).
async fn publish(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<Json<RunView>> {
    user.require(&[Role::Manager])?;
    let (view, holders) = ScheduleController::publish(&state.db, id, Utc::now()).await?;
    for email in publish_emails(&holders, view.run.week_start, state.cfg.org_tz) {
        state.mailer.send(email);
    }
    announce(&state, "run.published", &view.run);
    Ok(Json(view))
}

fn announce(state: &AppState, kind: &str, run: &ScheduleRun) {
    state.hub.publish(
        Room::Schedule,
        Event::new(
            kind,
            json!({ "runId": run.id, "weekStart": run.week_start }),
        ),
    );
}

/// One email per worker listing their shifts of the week, in local time.
pub fn publish_emails(holders: &[ShiftHolder], week_start: NaiveDate, tz: Tz) -> Vec<Email> {
    let mut emails: Vec<Email> = Vec::new();
    let mut current: Option<i64> = None;
    for h in holders {
        let line = format!(
            "- {} {}–{} at {}",
            h.starts_at.with_timezone(&tz).format("%a %b %-d"),
            h.starts_at.with_timezone(&tz).format("%-I:%M %p"),
            h.ends_at.with_timezone(&tz).format("%-I:%M %p"),
            h.station_name
        );
        if current == Some(h.worker_id) {
            if let Some(last) = emails.last_mut() {
                last.body.push_str(&format!("{line}\n"));
            }
            continue;
        }
        current = Some(h.worker_id);
        emails.push(Email {
            to: h.email.clone(),
            subject: format!(
                "Your schedule for the week of {}",
                week_start.format("%b %-d")
            ),
            body: format!(
                "Hi {},\n\nThe schedule for the week of {} is published. Your shifts:\n{line}\n",
                h.first_name,
                week_start.format("%A, %B %-d")
            ),
        });
    }
    for e in &mut emails {
        e.body
            .push_str("\nSee My Schedule in ShiftDeck for details.\n");
    }
    emails
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn holder(worker_id: i64, h: u32) -> ShiftHolder {
        ShiftHolder {
            worker_id,
            first_name: format!("W{worker_id}"),
            email: format!("w{worker_id}@example.com"),
            station_name: "Packing".into(),
            starts_at: Utc.with_ymd_and_hms(2026, 12, 7, h, 0, 0).unwrap(),
            ends_at: Utc.with_ymd_and_hms(2026, 12, 7, h + 4, 0, 0).unwrap(),
        }
    }

    #[test]
    fn one_email_per_worker_with_all_their_shifts() {
        let tz: Tz = "America/Detroit".parse().unwrap();
        let week = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let emails = publish_emails(&[holder(1, 14), holder(1, 19), holder(2, 14)], week, tz);
        assert_eq!(emails.len(), 2);
        assert_eq!(emails[0].to, "w1@example.com");
        assert_eq!(emails[0].subject, "Your schedule for the week of Dec 7");
        assert!(emails[0]
            .body
            .contains("Mon Dec 7 9:00 AM–1:00 PM at Packing"));
        assert!(emails[0].body.contains("2:00 PM–6:00 PM"));
        assert_eq!(emails[1].body.matches("- Mon").count(), 1);
    }
}
