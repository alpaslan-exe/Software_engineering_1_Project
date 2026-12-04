//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! `TimeOffRequest` entity (table `time_off_requests`): a worker's request to
//! be unscheduled for a date range. States: pending → approved / denied, or
//! canceled by the worker while pending.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::PgExecutor;

/// A time-off request joined with the worker's name (the API view).
#[derive(Clone, Debug, Serialize, PartialEq, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TimeOffRequest {
    pub id: i64,
    pub worker_id: i64,
    pub worker_name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub reason: String,
    pub state: String,
    pub created_at: DateTime<Utc>,
}

const SELECT: &str = "SELECT t.id, t.worker_id, w.first_name || ' ' || w.last_name AS worker_name,
        t.start_date, t.end_date, t.reason, t.state, t.created_at
   FROM time_off_requests t JOIN workers w ON w.id = t.worker_id";

impl TimeOffRequest {
    pub async fn find<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
    ) -> Result<Option<TimeOffRequest>, sqlx::Error> {
        sqlx::query_as::<_, TimeOffRequest>(&format!("{SELECT} WHERE t.id = $1"))
            .bind(id)
            .fetch_optional(ex)
            .await
    }

    /// Locks the request row for the rest of the transaction.
    pub async fn lock<'e>(ex: impl PgExecutor<'e>, id: i64) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar::<_, String>(
            "SELECT state FROM time_off_requests WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(ex)
        .await
    }

    /// A worker's own requests, newest first.
    pub async fn list_for_worker<'e>(
        ex: impl PgExecutor<'e>,
        worker_id: i64,
    ) -> Result<Vec<TimeOffRequest>, sqlx::Error> {
        sqlx::query_as::<_, TimeOffRequest>(&format!(
            "{SELECT} WHERE t.worker_id = $1 ORDER BY t.start_date DESC, t.id DESC"
        ))
        .bind(worker_id)
        .fetch_all(ex)
        .await
    }

    /// Every request, optionally in one state, oldest first (queue order).
    pub async fn list_by_state<'e>(
        ex: impl PgExecutor<'e>,
        state: Option<&str>,
    ) -> Result<Vec<TimeOffRequest>, sqlx::Error> {
        sqlx::query_as::<_, TimeOffRequest>(&format!(
            "{SELECT} WHERE ($1::text IS NULL OR t.state = $1) ORDER BY t.created_at, t.id"
        ))
        .bind(state)
        .fetch_all(ex)
        .await
    }

    pub async fn insert<'e>(
        ex: impl PgExecutor<'e>,
        worker_id: i64,
        start_date: NaiveDate,
        end_date: NaiveDate,
        reason: &str,
        now: DateTime<Utc>,
    ) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar::<_, i64>(
            "INSERT INTO time_off_requests (worker_id, start_date, end_date, reason, created_at)
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
        )
        .bind(worker_id)
        .bind(start_date)
        .bind(end_date)
        .bind(reason)
        .bind(now)
        .fetch_one(ex)
        .await
    }

    /// Moves a request to `state`, recording who decided and when.
    pub async fn set_state<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
        state: &str,
        decided_by: Option<i64>,
        now: DateTime<Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE time_off_requests SET state = $2, decided_by = $3, decided_at = $4 WHERE id = $1",
        )
        .bind(id)
        .bind(state)
        .bind(decided_by)
        .bind(now)
        .execute(ex)
        .await
        .map(|_| ())
    }
}
