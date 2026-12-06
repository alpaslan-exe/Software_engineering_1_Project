//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! `ScheduleRun` entity (table `schedule_runs`): one generated schedule for one
//! week, either a `draft` the manager can still change or `published`. The
//! database allows one draft and one published run per week (FR-5.3.5).

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::{PgConnection, PgExecutor};

/// One row of `schedule_runs` (the API view).
#[derive(Clone, Debug, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRun {
    pub id: i64,
    pub template_id: i64,
    pub week_start: NaiveDate,
    pub state: String,
    pub coverage_pct: f64,
    pub unfilled_count: i32,
    #[serde(skip)]
    pub published_at: Option<DateTime<Utc>>,
}

const COLUMNS: &str =
    "id, template_id, week_start, state, coverage_pct, unfilled_count, published_at";

impl ScheduleRun {
    pub fn is_draft(&self) -> bool {
        self.state == "draft"
    }

    pub async fn find<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
    ) -> Result<Option<ScheduleRun>, sqlx::Error> {
        sqlx::query_as::<_, ScheduleRun>(&format!(
            "SELECT {COLUMNS} FROM schedule_runs WHERE id = $1"
        ))
        .bind(id)
        .fetch_optional(ex)
        .await
    }

    /// Locks one run for the rest of the transaction.
    pub async fn find_for_update(
        tx: &mut PgConnection,
        id: i64,
    ) -> Result<Option<ScheduleRun>, sqlx::Error> {
        sqlx::query_as::<_, ScheduleRun>(&format!(
            "SELECT {COLUMNS} FROM schedule_runs WHERE id = $1 FOR UPDATE"
        ))
        .bind(id)
        .fetch_optional(tx)
        .await
    }

    /// The runs of one week (`week_start` given) or of every week, newest first.
    pub async fn list<'e>(
        ex: impl PgExecutor<'e>,
        week_start: Option<NaiveDate>,
    ) -> Result<Vec<ScheduleRun>, sqlx::Error> {
        sqlx::query_as::<_, ScheduleRun>(&format!(
            "SELECT {COLUMNS} FROM schedule_runs
              WHERE ($1::date IS NULL OR week_start = $1)
              ORDER BY week_start DESC, state, id DESC"
        ))
        .bind(week_start)
        .fetch_all(ex)
        .await
    }

    /// True when the week already has a published run (FR-5.3.5).
    pub async fn week_is_published(
        tx: &mut PgConnection,
        week_start: NaiveDate,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM schedule_runs WHERE week_start = $1 AND state = 'published')",
        )
        .bind(week_start)
        .fetch_one(tx)
        .await
    }

    /// Regenerating replaces the week's draft (its shifts go with it).
    pub async fn delete_draft(
        tx: &mut PgConnection,
        week_start: NaiveDate,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM schedule_runs WHERE week_start = $1 AND state = 'draft'")
            .bind(week_start)
            .execute(tx)
            .await
            .map(|_| ())
    }

    /// Inserts a new draft run with its coverage figures.
    pub async fn insert_draft(
        tx: &mut PgConnection,
        template_id: i64,
        week_start: NaiveDate,
        inputs_hash: &str,
        coverage_pct: f64,
        unfilled_count: i32,
        created_by: i64,
    ) -> Result<ScheduleRun, sqlx::Error> {
        sqlx::query_as::<_, ScheduleRun>(&format!(
            "INSERT INTO schedule_runs
                    (template_id, week_start, state, inputs_hash, coverage_pct, unfilled_count, created_by)
             VALUES ($1, $2, 'draft', $3, $4, $5, $6)
          RETURNING {COLUMNS}"
        ))
        .bind(template_id)
        .bind(week_start)
        .bind(inputs_hash)
        .bind(coverage_pct)
        .bind(unfilled_count)
        .bind(created_by)
        .fetch_one(tx)
        .await
    }

    /// Stores recomputed coverage after a reassign.
    pub async fn set_coverage(
        tx: &mut PgConnection,
        id: i64,
        coverage_pct: f64,
        unfilled_count: i32,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE schedule_runs SET coverage_pct = $2, unfilled_count = $3 WHERE id = $1")
            .bind(id)
            .bind(coverage_pct)
            .bind(unfilled_count)
            .execute(tx)
            .await
            .map(|_| ())
    }

    /// FR-5.5: the draft becomes the published schedule.
    pub async fn publish(
        tx: &mut PgConnection,
        id: i64,
        now: DateTime<Utc>,
    ) -> Result<ScheduleRun, sqlx::Error> {
        sqlx::query_as::<_, ScheduleRun>(&format!(
            "UPDATE schedule_runs SET state = 'published', published_at = $2
              WHERE id = $1 RETURNING {COLUMNS}"
        ))
        .bind(id)
        .bind(now)
        .fetch_one(tx)
        .await
    }
}
