//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! `TimeSheet` entity: a read model over `shifts` for a date range (IR-1.8;
//! FR-6.3, FR-6.4). Dates are local to the organization (ORG_TZ); a shift
//! belongs to the local date of its clock-in (no overnight shifts, A5).

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use sqlx::PgPool;

/// One shift with its worker and station, as a timesheet row.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct TimesheetRow {
    pub shift_id: i64,
    pub worker_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub badge_id: String,
    pub station_name: String,
    pub clock_in: DateTime<Utc>,
    pub clock_out: Option<DateTime<Utc>>,
    pub close_kind: Option<String>,
    pub is_late: bool,
    pub is_early: bool,
    pub is_walk_in: bool,
    pub is_auto_closed: bool,
}

impl TimesheetRow {
    /// Whole minutes worked (`None` while the shift is still open).
    pub fn duration_minutes(&self) -> Option<i64> {
        self.clock_out
            .map(|out| (out - self.clock_in).num_minutes())
    }

    /// Flags shown on timesheets and in the CSV (FR-2.3, FR-2.4, FR-2.5).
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

    /// Shifts whose local clock-in date is in `[from, to]`, for the given
    /// workers (all workers when `worker_ids` is `None`), oldest first.
    pub async fn list(
        db: &PgPool,
        worker_ids: Option<&[i64]>,
        from: NaiveDate,
        to: NaiveDate,
        tz: Tz,
    ) -> Result<Vec<TimesheetRow>, sqlx::Error> {
        sqlx::query_as::<_, TimesheetRow>(
            "SELECT s.id AS shift_id, w.id AS worker_id, w.first_name, w.last_name, w.badge_id,
                    st.name AS station_name, s.clock_in, s.clock_out, s.close_kind,
                    s.is_late, s.is_early, s.is_walk_in, s.is_auto_closed
               FROM shifts s
               JOIN workers w ON w.id = s.worker_id
               JOIN stations st ON st.id = s.station_id
              WHERE (s.clock_in AT TIME ZONE $3)::date BETWEEN $1 AND $2
                AND ($4::bigint[] IS NULL OR s.worker_id = ANY($4))
              ORDER BY w.last_name, w.first_name, s.clock_in",
        )
        .bind(from)
        .bind(to)
        .bind(tz.name())
        .bind(worker_ids)
        .fetch_all(db)
        .await
    }
}
