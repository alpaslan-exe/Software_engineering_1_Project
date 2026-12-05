//! Author: Yaseen (P3 Worker self-service & swaps)
//! ShiftClaimController (report 8.1): View My Schedule (UC-06), Claim Open Shift (UC-07),
//! plus the Worker Home summary (IR-1.13). FR-3.1, 3.2, 3.3, 3.3.1, 3.3.2.
//!
//! Time is passed in (`now`) so tests are deterministic (architecture doc §4).

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;
use serde_json::json;
use sqlx::PgPool;

use crate::control::p3_glue::{self as glue, conflict, db_err, not_found, Effects, RoomKey};
use crate::entity::swap_request::{self, SwapView};
use crate::error::AppError;

/// One of the worker's own shifts (GET /api/me/schedule).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleItem {
    pub id: i64,
    /// Local date (ORG_TZ) the shift starts on.
    pub date: NaiveDate,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub station_id: i64,
    pub station_name: String,
    pub state: String,
}

/// One claimable shift (GET /api/schedule/open-shifts).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenShiftItem {
    pub id: i64,
    pub date: NaiveDate,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub station_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeOffItem {
    pub id: i64,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub reason: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub swaps_incoming: Vec<SwapView>,
    pub swaps_outgoing: Vec<SwapView>,
    pub time_off: Vec<TimeOffItem>,
}

/// GET /api/me/home (IR-1.13).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeView {
    pub today_shifts: Vec<ScheduleItem>,
    pub week_scheduled_minutes: i64,
    /// Weekly hour cap in hours; null when not set.
    pub hour_cap: Option<i32>,
    pub open_shift_count: i64,
    pub next14_days: Vec<ScheduleItem>,
    pub pending: Pending,
}

#[derive(Debug, sqlx::FromRow)]
struct ShiftRow {
    id: i64,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    station_id: i64,
    station_name: String,
    state: String,
}

#[derive(Debug, sqlx::FromRow)]
struct LockRow {
    worker_id: Option<i64>,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    station_id: i64,
    run_state: String,
}

pub struct ShiftClaimController;

impl ShiftClaimController {
    /// The worker's shifts from local midnight today to 14 days later, published runs only (FR-3.1).
    pub async fn my_schedule(
        db: &PgPool,
        worker_id: i64,
        now: DateTime<Utc>,
    ) -> Result<Vec<ScheduleItem>, AppError> {
        let tz = glue::org_tz();
        let today = now.with_timezone(&tz).date_naive();
        let from = glue::local_midnight_utc(today, tz);
        let to = glue::local_midnight_utc(today + Duration::days(14), tz);
        let rows: Vec<ShiftRow> = sqlx::query_as(
            "SELECT ss.id, ss.starts_at, ss.ends_at, ss.station_id, st.name AS station_name, ss.state \
             FROM scheduled_shifts ss \
             JOIN schedule_runs sr ON sr.id = ss.run_id \
             JOIN stations st ON st.id = ss.station_id \
             WHERE ss.worker_id = $1 AND sr.state = 'published' \
               AND ss.state IN ('scheduled','missed','completed') \
               AND ss.starts_at >= $2 AND ss.starts_at < $3 \
             ORDER BY ss.starts_at, ss.id",
        )
        .bind(worker_id)
        .bind(from)
        .bind(to)
        .fetch_all(db)
        .await
        .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|r| ScheduleItem {
                id: r.id,
                date: r.starts_at.with_timezone(&tz).date_naive(),
                starts_at: r.starts_at,
                ends_at: r.ends_at,
                station_id: r.station_id,
                station_name: r.station_name,
                state: r.state,
            })
            .collect())
    }

    /// Open shifts of published runs that have not started (FR-3.2).
    pub async fn open_shifts(
        db: &PgPool,
        now: DateTime<Utc>,
    ) -> Result<Vec<OpenShiftItem>, AppError> {
        let tz = glue::org_tz();
        let rows: Vec<ShiftRow> = sqlx::query_as(
            "SELECT ss.id, ss.starts_at, ss.ends_at, ss.station_id, st.name AS station_name, ss.state \
             FROM scheduled_shifts ss \
             JOIN schedule_runs sr ON sr.id = ss.run_id \
             JOIN stations st ON st.id = ss.station_id \
             WHERE ss.worker_id IS NULL AND ss.state = 'open' AND sr.state = 'published' AND ss.starts_at > $1 \
             ORDER BY ss.starts_at, st.code, ss.id",
        )
        .bind(now)
        .fetch_all(db)
        .await
        .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|r| OpenShiftItem {
                id: r.id,
                date: r.starts_at.with_timezone(&tz).date_naive(),
                starts_at: r.starts_at,
                ends_at: r.ends_at,
                station_name: r.station_name,
            })
            .collect())
    }

    /// Claims an open shift for the worker (FR-3.3). One transaction; the shift row is locked so two
    /// workers cannot take the same shift.
    ///
    /// Errors: 404 `NOT_FOUND` (no such shift, or its run is still a draft);
    /// 409 `ALREADY_CLAIMED`; 409 `SHIFT_NOT_OPEN` (already started);
    /// 409 `OVERLAP` with `details.conflictingShift` (FR-3.3.1);
    /// 409 `OVER_HOUR_CAP` with `details.capHours` (FR-3.3.2).
    /// A worker with no weekly cap set (NULL) is not limited here.
    ///
    /// Returns the claimed shift and the effects to apply after commit.
    pub async fn claim(
        db: &PgPool,
        worker_id: i64,
        shift_id: i64,
        now: DateTime<Utc>,
    ) -> Result<(ScheduleItem, Effects), AppError> {
        let tz = glue::org_tz();
        let mut tx = db.begin().await.map_err(db_err)?;

        let row: Option<LockRow> = sqlx::query_as(
            "SELECT ss.worker_id, ss.starts_at, ss.ends_at, ss.station_id, sr.state AS run_state \
             FROM scheduled_shifts ss JOIN schedule_runs sr ON sr.id = ss.run_id \
             WHERE ss.id = $1 FOR UPDATE OF ss",
        )
        .bind(shift_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?;
        let row = match row {
            Some(r) if r.run_state == "published" => r,
            _ => return Err(not_found("Shift not found.")),
        };
        if row.worker_id.is_some() {
            return Err(conflict(
                "ALREADY_CLAIMED",
                "Someone already claimed this shift.",
                None,
            ));
        }
        if row.starts_at <= now {
            return Err(conflict(
                "SHIFT_NOT_OPEN",
                "This shift has already started.",
                None,
            ));
        }

        // FR-3.3.1: no overlap with the worker's own shifts.
        if let Some(c) =
            glue::find_overlap(&mut tx, worker_id, row.starts_at, row.ends_at, &[]).await?
        {
            return Err(conflict(
                "OVERLAP",
                format!(
                    "This shift overlaps your shift on {}.",
                    glue::fmt_range_local(c.starts_at, c.ends_at, tz)
                ),
                Some(
                    json!({ "conflictingShift": { "id": c.id, "startsAt": c.starts_at, "endsAt": c.ends_at } }),
                ),
            ));
        }

        // FR-3.3.2: weekly hour cap.
        let (cap,): (Option<i32>,) =
            sqlx::query_as("SELECT weekly_hour_cap FROM workers WHERE id = $1")
                .bind(worker_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db_err)?;
        if let Some(cap) = cap {
            let week = glue::week_start_for_instant(row.starts_at, tz);
            let scheduled = glue::scheduled_minutes_in_week(&mut tx, worker_id, week, &[]).await?;
            let shift_min = (row.ends_at - row.starts_at).num_minutes();
            if scheduled + shift_min > i64::from(cap) * 60 {
                return Err(conflict(
                    "OVER_HOUR_CAP",
                    format!("This shift would put you over your weekly hour cap of {cap} h."),
                    Some(json!({
                        "capHours": cap,
                        "scheduledHours": scheduled as f64 / 60.0,
                        "shiftHours": shift_min as f64 / 60.0
                    })),
                ));
            }
        }

        sqlx::query("UPDATE scheduled_shifts SET worker_id = $1, state = 'scheduled', updated_at = $3 WHERE id = $2")
            .bind(worker_id)
            .bind(shift_id)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        let (station_name,): (String,) = sqlx::query_as("SELECT name FROM stations WHERE id = $1")
            .bind(row.station_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;

        let mut fx = Effects::default();
        fx.event(
            RoomKey::Schedule,
            "open_shift.claimed",
            json!({ "shiftId": shift_id }),
        );
        let item = ScheduleItem {
            id: shift_id,
            date: row.starts_at.with_timezone(&tz).date_naive(),
            starts_at: row.starts_at,
            ends_at: row.ends_at,
            station_id: row.station_id,
            station_name,
            state: "scheduled".to_string(),
        };
        Ok((item, fx))
    }

    /// Everything Worker Home shows (IR-1.13).
    pub async fn home(
        db: &PgPool,
        worker_id: i64,
        now: DateTime<Utc>,
    ) -> Result<HomeView, AppError> {
        let tz = glue::org_tz();
        let today = now.with_timezone(&tz).date_naive();
        let next14 = Self::my_schedule(db, worker_id, now).await?;
        let today_shifts: Vec<ScheduleItem> =
            next14.iter().filter(|s| s.date == today).cloned().collect();
        let open_shift_count = Self::open_shifts(db, now).await?.len() as i64;

        let mut conn = db.acquire().await.map_err(db_err)?;
        let week = glue::week_start_of(today);
        let week_scheduled_minutes =
            glue::scheduled_minutes_in_week(&mut conn, worker_id, week, &[]).await?;
        let (hour_cap,): (Option<i32>,) =
            sqlx::query_as("SELECT weekly_hour_cap FROM workers WHERE id = $1")
                .bind(worker_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(db_err)?;
        let (outgoing, incoming) = swap_request::list_for_worker(&mut conn, worker_id, true)
            .await
            .map_err(db_err)?;

        // Read-only look at P4's table (doc §7: other parts may add read-only queries).
        let time_off: Vec<(i64, NaiveDate, NaiveDate, String, String)> = sqlx::query_as(
            "SELECT id, start_date, end_date, reason, state FROM time_off_requests \
             WHERE worker_id = $1 AND state = 'pending' ORDER BY start_date, id",
        )
        .bind(worker_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db_err)?;

        Ok(HomeView {
            today_shifts,
            week_scheduled_minutes,
            hour_cap,
            open_shift_count,
            next14_days: next14,
            pending: Pending {
                swaps_incoming: incoming,
                swaps_outgoing: outgoing,
                time_off: time_off
                    .into_iter()
                    .map(|(id, start_date, end_date, reason, state)| TimeOffItem {
                        id,
                        start_date,
                        end_date,
                        reason,
                        state,
                    })
                    .collect(),
            },
        })
    }
}
