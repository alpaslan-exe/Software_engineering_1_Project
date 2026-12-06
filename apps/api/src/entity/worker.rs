//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! `Worker` entity (table `workers`): a person who clocks in and works shifts,
//! created by a Manager (FR-1.9). Linked to 0..1 accounts (FR-1.7).

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgExecutor;

/// One row of `workers`.
#[derive(Clone, Debug, sqlx::FromRow)]
pub struct Worker {
    pub id: i64,
    pub user_id: Option<i64>,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub badge_id: String,
    pub active: bool,
    pub weekly_hour_cap: Option<i32>,
    pub created_at: DateTime<Utc>,
}

/// The API view of a worker record (`GET /api/workers`).
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkerView {
    pub id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub badge_id: String,
    pub active: bool,
    pub hour_cap: Option<i32>,
    pub account_id: Option<i64>,
}

impl From<Worker> for WorkerView {
    fn from(w: Worker) -> Self {
        Self {
            id: w.id,
            first_name: w.first_name,
            last_name: w.last_name,
            email: w.email,
            badge_id: w.badge_id,
            active: w.active,
            hour_cap: w.weekly_hour_cap,
            account_id: w.user_id,
        }
    }
}

impl Worker {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }

    pub async fn find_by_id<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
    ) -> Result<Option<Worker>, sqlx::Error> {
        sqlx::query_as::<_, Worker>("SELECT * FROM workers WHERE id = $1")
            .bind(id)
            .fetch_optional(ex)
            .await
    }

    /// Like [`find_by_id`](Self::find_by_id) but locks the row for the transaction.
    pub async fn find_by_id_for_update<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
    ) -> Result<Option<Worker>, sqlx::Error> {
        sqlx::query_as::<_, Worker>("SELECT * FROM workers WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(ex)
            .await
    }

    /// Every worker record, optionally only active or only inactive ones.
    pub async fn list<'e>(
        ex: impl PgExecutor<'e>,
        active: Option<bool>,
    ) -> Result<Vec<Worker>, sqlx::Error> {
        sqlx::query_as::<_, Worker>(
            "SELECT * FROM workers WHERE ($1::boolean IS NULL OR active = $1)
              ORDER BY last_name, first_name, id",
        )
        .bind(active)
        .fetch_all(ex)
        .await
    }

    pub async fn badge_taken<'e>(
        ex: impl PgExecutor<'e>,
        badge_id: &str,
        except_id: Option<i64>,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM workers WHERE badge_id = $1 AND id IS DISTINCT FROM $2)",
        )
        .bind(badge_id)
        .bind(except_id)
        .fetch_one(ex)
        .await
    }

    /// Inserts a new, active worker record (FR-1.9).
    pub async fn insert<'e>(ex: impl PgExecutor<'e>, w: &NewWorker) -> Result<Worker, sqlx::Error> {
        sqlx::query_as::<_, Worker>(
            "INSERT INTO workers (first_name, last_name, email, badge_id, weekly_hour_cap)
             VALUES ($1, $2, $3, $4, $5) RETURNING *",
        )
        .bind(&w.first_name)
        .bind(&w.last_name)
        .bind(&w.email)
        .bind(&w.badge_id)
        .bind(w.hour_cap)
        .fetch_one(ex)
        .await
    }

    /// Writes every editable field back (FR-1.9, FR-1.10, FR-5.2).
    pub async fn save<'e>(ex: impl PgExecutor<'e>, w: &Worker) -> Result<Worker, sqlx::Error> {
        sqlx::query_as::<_, Worker>(
            "UPDATE workers SET first_name = $2, last_name = $3, email = $4, badge_id = $5,
                    active = $6, weekly_hour_cap = $7
              WHERE id = $1 RETURNING *",
        )
        .bind(w.id)
        .bind(&w.first_name)
        .bind(&w.last_name)
        .bind(&w.email)
        .bind(&w.badge_id)
        .bind(w.active)
        .bind(w.weekly_hour_cap)
        .fetch_one(ex)
        .await
    }

    /// Removes the link from whichever worker record is linked to `user_id`.
    pub async fn unlink_account<'e>(
        ex: impl PgExecutor<'e>,
        user_id: i64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE workers SET user_id = NULL WHERE user_id = $1")
            .bind(user_id)
            .execute(ex)
            .await
            .map(|_| ())
    }

    /// Links this worker record to `user_id` (FR-1.7).
    pub async fn link_account<'e>(
        ex: impl PgExecutor<'e>,
        worker_id: i64,
        user_id: i64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE workers SET user_id = $2 WHERE id = $1")
            .bind(worker_id)
            .bind(user_id)
            .execute(ex)
            .await
            .map(|_| ())
    }

    /// P1 (badge tap, FR-2.1.1, FR-1.10): the **active** worker with this badge,
    /// locked for the transaction so two taps of one badge run one after the other.
    /// An inactive worker's badge is treated as unknown.
    pub async fn find_active_by_badge_for_update<'e>(
        ex: impl PgExecutor<'e>,
        badge_id: &str,
    ) -> Result<Option<Worker>, sqlx::Error> {
        sqlx::query_as::<_, Worker>(
            "SELECT * FROM workers WHERE badge_id = $1 AND active FOR UPDATE",
        )
        .bind(badge_id)
        .fetch_optional(ex)
        .await
    }
}

/// Input for a new worker record.
#[derive(Clone, Debug)]
pub struct NewWorker {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub badge_id: String,
    pub hour_cap: Option<i32>,
}
