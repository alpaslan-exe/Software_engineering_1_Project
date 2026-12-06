//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! `Shift` entity (table `shifts`): one actual clock-in/clock-out pair.
//! An open shift (`clock_out` NULL) means the worker is on the floor; the
//! database allows at most one open shift per worker (NFR-3.1).
//!
//! This file also holds P1's two queries on `scheduled_shifts` (finding the
//! scheduled shift a clock-in links to, and updating its state), so the
//! clock-in logic does not depend on P2's entity file.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgConnection, PgExecutor};

/// One row of `shifts`.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Shift {
    pub id: i64,
    pub worker_id: i64,
    pub station_id: i64,
    pub scheduled_shift_id: Option<i64>,
    pub clock_in: DateTime<Utc>,
    pub clock_out: Option<DateTime<Utc>>,
    pub close_kind: Option<String>,
    pub close_reason: Option<String>,
    pub closed_by: Option<i64>,
    pub is_late: bool,
    pub is_early: bool,
    pub is_walk_in: bool,
    pub is_auto_closed: bool,
    pub is_overtime: bool,
}

/// The API view of a shift (force clock-out response, timesheets).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShiftView {
    pub id: i64,
    pub worker_id: i64,
    pub station_id: i64,
    pub scheduled_shift_id: Option<i64>,
    pub clock_in: DateTime<Utc>,
    pub clock_out: Option<DateTime<Utc>>,
    pub close_kind: Option<String>,
    pub close_reason: Option<String>,
    pub duration_minutes: Option<i64>,
    pub flags: Vec<&'static str>,
}

impl Shift {
    /// Whole minutes between clock-in and clock-out (`None` while open).
    pub fn duration_minutes(&self) -> Option<i64> {
        self.clock_out
            .map(|out| (out - self.clock_in).num_minutes())
    }

    /// Timesheet flags (FR-2.4, FR-2.5, FR-2.3): late, early, walk_in, auto_closed, forced.
    pub fn flags(&self) -> Vec<&'static str> {
        let mut flags = Vec::new();
        if self.is_late {
            flags.push("late");
        }
        if self.is_early {
            flags.push("early");
        }
        if self.is_walk_in {
            flags.push("walk_in");
        }
        if self.is_auto_closed {
            flags.push("auto_closed");
        }
        if self.close_kind.as_deref() == Some("forced") {
            flags.push("forced");
        }
        flags
    }

    pub fn view(&self) -> ShiftView {
        ShiftView {
            id: self.id,
            worker_id: self.worker_id,
            station_id: self.station_id,
            scheduled_shift_id: self.scheduled_shift_id,
            clock_in: self.clock_in,
            clock_out: self.clock_out,
            close_kind: self.close_kind.clone(),
            close_reason: self.close_reason.clone(),
            duration_minutes: self.duration_minutes(),
            flags: self.flags(),
        }
    }

    pub async fn find_by_id<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
    ) -> Result<Option<Shift>, sqlx::Error> {
        sqlx::query_as::<_, Shift>("SELECT * FROM shifts WHERE id = $1")
            .bind(id)
            .fetch_optional(ex)
            .await
    }

    /// Locks one shift for the rest of the transaction.
    pub async fn find_by_id_for_update(
        tx: &mut PgConnection,
        id: i64,
    ) -> Result<Option<Shift>, sqlx::Error> {
        sqlx::query_as::<_, Shift>("SELECT * FROM shifts WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(tx)
            .await
    }

    /// The worker's open shift (clocked in, not out), locked for the transaction.
    pub async fn find_open_for_update(
        tx: &mut PgConnection,
        worker_id: i64,
    ) -> Result<Option<Shift>, sqlx::Error> {
        sqlx::query_as::<_, Shift>(
            "SELECT * FROM shifts WHERE worker_id = $1 AND clock_out IS NULL FOR UPDATE",
        )
        .bind(worker_id)
        .fetch_optional(tx)
        .await
    }

    /// Starts a shift (clock-in). Returns the new row.
    pub async fn insert_clock_in(
        tx: &mut PgConnection,
        worker_id: i64,
        station_id: i64,
        scheduled_shift_id: Option<i64>,
        clock_in: DateTime<Utc>,
        is_late: bool,
    ) -> Result<Shift, sqlx::Error> {
        sqlx::query_as::<_, Shift>(
            "INSERT INTO shifts (worker_id, station_id, scheduled_shift_id, clock_in, is_late, is_walk_in)
             VALUES ($1, $2, $3, $4, $5, $3 IS NULL)
             RETURNING *",
        )
        .bind(worker_id)
        .bind(station_id)
        .bind(scheduled_shift_id)
        .bind(clock_in)
        .bind(is_late)
        .fetch_one(tx)
        .await
    }

    /// Ends an open shift. `close_kind` is `tap`, `forced` or `auto`.
    #[allow(clippy::too_many_arguments)]
    pub async fn close(
        tx: &mut PgConnection,
        id: i64,
        clock_out: DateTime<Utc>,
        close_kind: &str,
        close_reason: Option<&str>,
        closed_by: Option<i64>,
        is_early: bool,
    ) -> Result<Shift, sqlx::Error> {
        sqlx::query_as::<_, Shift>(
            "UPDATE shifts
                SET clock_out = $2, close_kind = $3, close_reason = $4, closed_by = $5,
                    is_early = $6, is_auto_closed = ($3 = 'auto')
              WHERE id = $1
          RETURNING *",
        )
        .bind(id)
        .bind(clock_out)
        .bind(close_kind)
        .bind(close_reason)
        .bind(closed_by)
        .bind(is_early)
        .fetch_one(tx)
        .await
    }

    /// Open shifts that were opened before `cutoff` (for the nightly auto-close job).
    pub async fn open_ids_before<'e>(
        ex: impl PgExecutor<'e>,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<i64>, sqlx::Error> {
        sqlx::query_scalar("SELECT id FROM shifts WHERE clock_out IS NULL AND clock_in < $1")
            .bind(cutoff)
            .fetch_all(ex)
            .await
    }
}

/// The part of a scheduled shift that a clock-in or clock-out needs.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct ScheduledSlot {
    pub id: i64,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub state: String,
}

impl ScheduledSlot {
    /// FR-2.1.4: the worker's published scheduled shift at this station whose
    /// clock-in window `[start − 15 min, end]` contains `now`, still `scheduled`
    /// or already marked `missed`. Locked for the transaction.
    pub async fn find_match_for_update(
        tx: &mut PgConnection,
        worker_id: i64,
        station_id: i64,
        now: DateTime<Utc>,
    ) -> Result<Option<ScheduledSlot>, sqlx::Error> {
        sqlx::query_as::<_, ScheduledSlot>(
            "SELECT ss.id, ss.starts_at, ss.ends_at, ss.state
               FROM scheduled_shifts ss
               JOIN schedule_runs r ON r.id = ss.run_id
              WHERE r.state = 'published'
                AND ss.worker_id = $1
                AND ss.station_id = $2
                AND ss.state IN ('scheduled', 'missed')
                AND ss.starts_at - INTERVAL '15 minutes' <= $3
                AND $3 <= ss.ends_at
              ORDER BY ss.starts_at
              LIMIT 1
                FOR UPDATE OF ss",
        )
        .bind(worker_id)
        .bind(station_id)
        .bind(now)
        .fetch_optional(tx)
        .await
    }

    pub async fn find_by_id(
        tx: &mut PgConnection,
        id: i64,
    ) -> Result<Option<ScheduledSlot>, sqlx::Error> {
        sqlx::query_as::<_, ScheduledSlot>(
            "SELECT id, starts_at, ends_at, state FROM scheduled_shifts WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(tx)
        .await
    }

    /// Sets the state (`scheduled` when a missed shift is attended late,
    /// `completed` when its linked shift is clocked out).
    pub async fn set_state(
        tx: &mut PgConnection,
        id: i64,
        state: &str,
        now: DateTime<Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE scheduled_shifts SET state = $2, updated_at = $3 WHERE id = $1")
            .bind(id)
            .bind(state)
            .bind(now)
            .execute(tx)
            .await
            .map(|_| ())
    }

    /// FR-2.4.1: marks every published, still-`scheduled` shift `missed` when it
    /// started more than 15 minutes ago and nobody clocked in to it.
    pub async fn mark_missed<'e>(
        ex: impl PgExecutor<'e>,
        now: DateTime<Utc>,
    ) -> Result<Vec<i64>, sqlx::Error> {
        sqlx::query_scalar(
            "UPDATE scheduled_shifts ss
                SET state = 'missed', updated_at = $1
               FROM schedule_runs r
              WHERE r.id = ss.run_id
                AND r.state = 'published'
                AND ss.state = 'scheduled'
                AND ss.worker_id IS NOT NULL
                AND ss.starts_at + INTERVAL '15 minutes' < $1
                AND ss.ends_at > $1 - INTERVAL '1 day'
                AND NOT EXISTS (SELECT 1 FROM shifts s WHERE s.scheduled_shift_id = ss.id)
          RETURNING ss.id",
        )
        .bind(now)
        .fetch_all(ex)
        .await
    }
}
