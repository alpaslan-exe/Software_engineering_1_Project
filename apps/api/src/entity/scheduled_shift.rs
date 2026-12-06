//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! `ScheduledShift` entity (table `scheduled_shifts`): one planned shift of a
//! schedule run. `worker_id` NULL with state `open` is an unfilled head-count
//! in a draft, and a claimable open shift once the run is published (FR-5.5).
//!
//! This file holds the queries the Schedule Builder needs. P1 keeps its own
//! clock-in queries in `entity/shift.rs`; P3's claim and swap rules use
//! `control/p3_glue.rs`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgConnection, PgExecutor};

/// One row of `scheduled_shifts` (the API view in a run).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledShift {
    pub id: i64,
    #[serde(skip)]
    pub run_id: i64,
    pub worker_id: Option<i64>,
    pub station_id: i64,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub state: String,
}

const COLUMNS: &str = "id, run_id, worker_id, station_id, starts_at, ends_at, state";

/// A worker with their minutes in a run (`workers` in the run view).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct RunWorker {
    pub id: i64,
    pub first_name: String,
    pub last_name: String,
    pub scheduled_minutes: i64,
    pub hour_cap: Option<i32>,
}

impl ScheduledShift {
    pub fn minutes(&self) -> i64 {
        (self.ends_at - self.starts_at).num_minutes()
    }

    /// The run's shifts by start time, station, ID.
    pub async fn for_run<'e>(
        ex: impl PgExecutor<'e>,
        run_id: i64,
    ) -> Result<Vec<ScheduledShift>, sqlx::Error> {
        sqlx::query_as::<_, ScheduledShift>(&format!(
            "SELECT {COLUMNS} FROM scheduled_shifts WHERE run_id = $1 ORDER BY starts_at, station_id, id"
        ))
        .bind(run_id)
        .fetch_all(ex)
        .await
    }

    /// One shift of a run, locked for the transaction.
    pub async fn find_in_run_for_update(
        tx: &mut PgConnection,
        run_id: i64,
        id: i64,
    ) -> Result<Option<ScheduledShift>, sqlx::Error> {
        sqlx::query_as::<_, ScheduledShift>(&format!(
            "SELECT {COLUMNS} FROM scheduled_shifts WHERE run_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(run_id)
        .bind(id)
        .fetch_optional(tx)
        .await
    }

    /// Adds a generated head-count unit to a draft (`worker_id` NULL = open).
    #[allow(clippy::too_many_arguments)]
    pub async fn insert(
        tx: &mut PgConnection,
        run_id: i64,
        slot_id: i64,
        station_id: i64,
        worker_id: Option<i64>,
        starts_at: DateTime<Utc>,
        ends_at: DateTime<Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO scheduled_shifts (run_id, demand_slot_id, station_id, worker_id, starts_at, ends_at, state)
             VALUES ($1, $2, $3, $4, $5, $6, CASE WHEN $4::bigint IS NULL THEN 'open' ELSE 'scheduled' END)",
        )
        .bind(run_id)
        .bind(slot_id)
        .bind(station_id)
        .bind(worker_id)
        .bind(starts_at)
        .bind(ends_at)
        .execute(tx)
        .await
        .map(|_| ())
    }

    /// Moves a shift to a worker, or back to Unfilled when `worker_id` is NULL.
    pub async fn set_worker(
        tx: &mut PgConnection,
        id: i64,
        worker_id: Option<i64>,
        now: DateTime<Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE scheduled_shifts
                SET worker_id = $2,
                    state = CASE WHEN $2::bigint IS NULL THEN 'open' ELSE 'scheduled' END,
                    updated_at = $3
              WHERE id = $1",
        )
        .bind(id)
        .bind(worker_id)
        .bind(now)
        .execute(tx)
        .await
        .map(|_| ())
    }

    /// Shifts the worker holds in published runs between two instants
    /// (other weeks' runs, used as fixed commitments by the generator).
    pub async fn published_for_worker_between<'e>(
        ex: impl PgExecutor<'e>,
        worker_id: i64,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<ScheduledShift>, sqlx::Error> {
        sqlx::query_as::<_, ScheduledShift>(
            "SELECT ss.id, ss.run_id, ss.worker_id, ss.station_id, ss.starts_at, ss.ends_at, ss.state
               FROM scheduled_shifts ss JOIN schedule_runs r ON r.id = ss.run_id
              WHERE r.state = 'published' AND ss.worker_id = $1
                AND ss.state IN ('scheduled', 'missed', 'completed')
                AND ss.starts_at < $3 AND ss.ends_at > $2",
        )
        .bind(worker_id)
        .bind(from)
        .bind(to)
        .fetch_all(ex)
        .await
    }

    /// Active workers with their scheduled minutes in this run.
    pub async fn run_workers<'e>(
        ex: impl PgExecutor<'e>,
        run_id: i64,
    ) -> Result<Vec<RunWorker>, sqlx::Error> {
        sqlx::query_as::<_, RunWorker>(
            "SELECT w.id, w.first_name, w.last_name, w.weekly_hour_cap AS hour_cap,
                    COALESCE((SELECT SUM(EXTRACT(EPOCH FROM (ss.ends_at - ss.starts_at)) / 60)::bigint
                                FROM scheduled_shifts ss
                               WHERE ss.run_id = $1 AND ss.worker_id = w.id), 0)::bigint AS scheduled_minutes
               FROM workers w
              WHERE w.active
              ORDER BY w.last_name, w.first_name, w.id",
        )
        .bind(run_id)
        .fetch_all(ex)
        .await
    }

    /// Workers who hold at least one shift in the run, with their shifts (for the publish emails).
    pub async fn holders<'e>(
        ex: impl PgExecutor<'e>,
        run_id: i64,
    ) -> Result<Vec<ShiftHolder>, sqlx::Error> {
        sqlx::query_as::<_, ShiftHolder>(
            "SELECT w.id AS worker_id, w.first_name, w.email, st.name AS station_name,
                    ss.starts_at, ss.ends_at
               FROM scheduled_shifts ss
               JOIN workers w ON w.id = ss.worker_id
               JOIN stations st ON st.id = ss.station_id
              WHERE ss.run_id = $1
              ORDER BY w.id, ss.starts_at",
        )
        .bind(run_id)
        .fetch_all(ex)
        .await
    }
}

/// One shift of a worker in a run, with what the publish email needs.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct ShiftHolder {
    pub worker_id: i64,
    pub first_name: String,
    pub email: String,
    pub station_name: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}
