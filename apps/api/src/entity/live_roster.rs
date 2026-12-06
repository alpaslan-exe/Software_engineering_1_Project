//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! `LiveRoster` entity: the read model behind the Live Roster screen (IR-1.7,
//! FR-6.1, FR-6.2): who is on the floor right now and three counts.

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use serde::Serialize;
use sqlx::PgPool;

/// One worker on the floor (an open shift).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OnFloor {
    pub shift_id: i64,
    pub worker_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub station_id: i64,
    pub station_name: String,
    pub clock_in: DateTime<Utc>,
    pub is_late: bool,
    pub is_walk_in: bool,
}

/// The three numbers at the top of the Live Roster (FR-6.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RosterCounts {
    pub on_floor: i64,
    /// Open shifts in published runs that have not started yet (claimable).
    pub open_shifts_unclaimed: i64,
    /// Today's scheduled shifts (local date) with no clock-in 15 minutes after the start.
    pub missed_today: i64,
}

/// `GET /api/roster`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRoster {
    pub on_floor: Vec<OnFloor>,
    pub counts: RosterCounts,
}

impl LiveRoster {
    pub async fn load(db: &PgPool, now: DateTime<Utc>, tz: Tz) -> Result<LiveRoster, sqlx::Error> {
        let on_floor = sqlx::query_as::<_, OnFloor>(
            "SELECT s.id AS shift_id, w.id AS worker_id, w.first_name, w.last_name,
                    st.id AS station_id, st.name AS station_name, s.clock_in, s.is_late, s.is_walk_in
               FROM shifts s
               JOIN workers w ON w.id = s.worker_id
               JOIN stations st ON st.id = s.station_id
              WHERE s.clock_out IS NULL
              ORDER BY st.name, s.clock_in",
        )
        .fetch_all(db)
        .await?;

        let open_shifts_unclaimed: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM scheduled_shifts ss
               JOIN schedule_runs r ON r.id = ss.run_id
              WHERE r.state = 'published' AND ss.state = 'open' AND ss.starts_at > $1",
        )
        .bind(now)
        .fetch_one(db)
        .await?;

        // Counted from the data, so it is right even before the missed-shift job runs.
        let missed_today: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM scheduled_shifts ss
               JOIN schedule_runs r ON r.id = ss.run_id
              WHERE r.state = 'published'
                AND (ss.starts_at AT TIME ZONE $2)::date = ($1 AT TIME ZONE $2)::date
                AND (ss.state = 'missed'
                     OR (ss.state = 'scheduled'
                         AND ss.starts_at + INTERVAL '15 minutes' < $1
                         AND NOT EXISTS (SELECT 1 FROM shifts s WHERE s.scheduled_shift_id = ss.id)))",
        )
        .bind(now)
        .bind(tz.name())
        .fetch_one(db)
        .await?;

        Ok(LiveRoster {
            counts: RosterCounts {
                on_floor: on_floor.len() as i64,
                open_shifts_unclaimed,
                missed_today,
            },
            on_floor,
        })
    }
}
