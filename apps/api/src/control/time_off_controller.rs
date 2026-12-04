//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! `TimeOffController` «control»: Request Time Off (UC-11) and Decide Time-Off
//! Request (UC-12). FR-3.4, 3.4.1, 3.5, 3.5.1, 3.8.
//!
//! Controllers take `now` as an argument so tests are deterministic. Emails
//! and realtime events are sent by the handler after the transaction commits.

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use sqlx::{PgConnection, PgPool};

use crate::{
    control::swap_controller::SwapController,
    entity::{time_off_request::TimeOffRequest, worker::Worker},
    error::{AppError, AppResult},
};

/// Longest reason accepted, in characters.
pub const MAX_REASON_LEN: usize = 500;

/// The result of a supervisor's decision.
#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub request: TimeOffRequest,
    /// Scheduled shifts unassigned by an approval (FR-3.5.1); empty on denial.
    pub reopened_shift_ids: Vec<i64>,
    /// Swap requests made stale by the reopened shifts (FR-4.5).
    pub stale_swap_ids: Vec<i64>,
    /// Who to notify: the worker's email and linked account, if any.
    pub worker_email: String,
    pub worker_user_id: Option<i64>,
}

/// `TimeOffController` «control»: Request Time Off and Decide Time-Off Request.
/// Stateless; every method takes its inputs, including `now`.
pub struct TimeOffController;

impl TimeOffController {
    /// A worker's own requests (IR-1.12).
    pub async fn list_for_worker(db: &PgPool, worker_id: i64) -> AppResult<Vec<TimeOffRequest>> {
        Ok(TimeOffRequest::list_for_worker(db, worker_id).await?)
    }

    /// The Supervisor Queue's view: requests in `state` (all when `None`).
    pub async fn list_by_state(db: &PgPool, state: Option<&str>) -> AppResult<Vec<TimeOffRequest>> {
        if let Some(s) = state {
            if !matches!(s, "pending" | "approved" | "denied" | "canceled") {
                return Err(AppError::unprocessable(
                    "VALIDATION",
                    "state must be pending, approved, denied or canceled.",
                ));
            }
        }
        Ok(TimeOffRequest::list_by_state(db, state).await?)
    }

    /// FR-3.4: records a pending request. FR-3.4.1: an end date before the start
    /// date is rejected with 422 END_BEFORE_START.
    pub async fn submit(
        db: &PgPool,
        worker_id: i64,
        start_date: NaiveDate,
        end_date: NaiveDate,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<TimeOffRequest> {
        if end_date < start_date {
            return Err(AppError::unprocessable(
                "END_BEFORE_START",
                "The end date is before the start date.",
            ));
        }
        let reason = reason.trim();
        if reason.chars().count() > MAX_REASON_LEN {
            return Err(AppError::unprocessable(
                "VALIDATION",
                format!("The reason can be at most {MAX_REASON_LEN} characters."),
            ));
        }
        let id = TimeOffRequest::insert(db, worker_id, start_date, end_date, reason, now).await?;
        Self::find(db, id).await
    }

    /// FR-3.8: the worker cancels their own pending request.
    pub async fn cancel(
        db: &PgPool,
        worker_id: i64,
        request_id: i64,
        now: DateTime<Utc>,
    ) -> AppResult<TimeOffRequest> {
        let mut tx = db.begin().await?;
        let request = Self::lock_pending(&mut tx, request_id, "canceled").await?;
        if request.worker_id != worker_id {
            return Err(AppError::not_authorized());
        }
        TimeOffRequest::set_state(&mut *tx, request_id, "canceled", None, now).await?;
        tx.commit().await?;
        Self::find(db, request_id).await
    }

    /// FR-3.5, FR-3.5.1: approves a pending request. In one transaction it sets
    /// the request `approved`, unassigns every not-yet-started scheduled shift
    /// of the worker in a published run whose local date falls in the range
    /// (each becomes an open shift), and marks swap requests on those shifts
    /// stale (FR-4.5).
    pub async fn approve(
        db: &PgPool,
        request_id: i64,
        supervisor_id: i64,
        now: DateTime<Utc>,
        tz: Tz,
    ) -> AppResult<Decision> {
        let mut tx = db.begin().await?;
        let request = Self::lock_pending(&mut tx, request_id, "approved").await?;
        TimeOffRequest::set_state(&mut *tx, request_id, "approved", Some(supervisor_id), now)
            .await?;
        let reopened = reopen_overlapping_shifts(
            &mut tx,
            request.worker_id,
            request.start_date,
            request.end_date,
            now,
            tz,
        )
        .await?;
        let stale = SwapController::mark_stale_for_shifts(&mut tx, &reopened).await?;
        tx.commit().await?;
        Self::decision(db, request_id, request.worker_id, reopened, stale).await
    }

    /// FR-3.5: denies a pending request; the schedule is unchanged.
    pub async fn deny(
        db: &PgPool,
        request_id: i64,
        supervisor_id: i64,
        now: DateTime<Utc>,
    ) -> AppResult<Decision> {
        let mut tx = db.begin().await?;
        let request = Self::lock_pending(&mut tx, request_id, "denied").await?;
        TimeOffRequest::set_state(&mut *tx, request_id, "denied", Some(supervisor_id), now).await?;
        tx.commit().await?;
        Self::decision(db, request_id, request.worker_id, vec![], vec![]).await
    }

    /// Locks the request and checks it is still pending (409 STATE_CONFLICT otherwise).
    async fn lock_pending(
        tx: &mut PgConnection,
        request_id: i64,
        target: &str,
    ) -> AppResult<TimeOffRequest> {
        let state = TimeOffRequest::lock(&mut *tx, request_id)
            .await?
            .ok_or_else(not_found)?;
        if state != "pending" {
            return Err(AppError::conflict(
                "STATE_CONFLICT",
                format!("This request is already {state} and cannot be {target}."),
            )
            .with_details(serde_json::json!({ "state": state })));
        }
        TimeOffRequest::find(&mut *tx, request_id)
            .await?
            .ok_or_else(not_found)
    }

    async fn find(db: &PgPool, id: i64) -> AppResult<TimeOffRequest> {
        TimeOffRequest::find(db, id).await?.ok_or_else(not_found)
    }

    async fn decision(
        db: &PgPool,
        request_id: i64,
        worker_id: i64,
        reopened_shift_ids: Vec<i64>,
        stale_swap_ids: Vec<i64>,
    ) -> AppResult<Decision> {
        let request = Self::find(db, request_id).await?;
        let worker = Worker::find_by_id(db, worker_id)
            .await?
            .ok_or_else(AppError::internal)?;
        Ok(Decision {
            request,
            reopened_shift_ids,
            stale_swap_ids,
            worker_email: worker.email,
            worker_user_id: worker.user_id,
        })
    }
}

fn not_found() -> AppError {
    AppError::not_found("NOT_FOUND", "Time-off request not found.")
}

/// Unassigns the worker's scheduled shifts that fall inside the time off.
///
/// Only shifts in published runs that have not started yet are reopened: a
/// draft is regenerated by the manager (the generator skips approved time
/// off), and a shift already under way is history. Shifts never cross
/// midnight (A5), so the local start date decides the overlap.
async fn reopen_overlapping_shifts(
    tx: &mut PgConnection,
    worker_id: i64,
    start_date: NaiveDate,
    end_date: NaiveDate,
    now: DateTime<Utc>,
    tz: Tz,
) -> AppResult<Vec<i64>> {
    let mut ids = sqlx::query_scalar::<_, i64>(
        "UPDATE scheduled_shifts ss
            SET worker_id = NULL, state = 'open', updated_at = $5
           FROM schedule_runs r
          WHERE r.id = ss.run_id
            AND r.state = 'published'
            AND ss.worker_id = $1
            AND ss.state = 'scheduled'
            AND ss.starts_at > $5
            AND (ss.starts_at AT TIME ZONE $4)::date BETWEEN $2 AND $3
      RETURNING ss.id",
    )
    .bind(worker_id)
    .bind(start_date)
    .bind(end_date)
    .bind(tz.name())
    .bind(now)
    .fetch_all(&mut *tx)
    .await?;
    ids.sort_unstable();
    Ok(ids)
}
