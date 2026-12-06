//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! `ClockController` «control»: Clock In (UC-02), Clock Out (UC-03), Force
//! Clock-Out (UC-15) and the automatic closing of forgotten shifts (FR-2.5).
//! It implements sequence diagrams 7.1 (clock in) and 7.2 (clock out).
//!
//! Every method takes `now` as an argument, so the black-box and basis-path
//! tests can place a tap at an exact instant (e.g. exactly 16 h after a
//! clock-in). Realtime events are published by the HTTP handler after the
//! transaction commits, using the [`TapResult`] returned here.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sqlx::{PgConnection, PgPool};

use crate::{
    boundary::http::extract::KioskAuth,
    entity::{
        shift::{ScheduledSlot, Shift, ShiftView},
        worker::Worker,
    },
    error::{AppError, AppResult},
};

/// An open shift older than this is treated as forgotten (FR-2.5).
pub const AUTO_CLOSE_AFTER: Duration = Duration::hours(16);
/// A forgotten shift is closed this long after its clock-in (FR-2.5).
pub const AUTO_CLOSE_LENGTH: Duration = Duration::hours(8);
/// A clock-in links to a scheduled shift from this long before its start (FR-2.1.4).
pub const EARLY_CLOCK_IN: Duration = Duration::minutes(15);
/// More than this after the start is late; more than this before the end is early (FR-2.4).
pub const GRACE: Duration = Duration::minutes(5);

/// What a badge tap did (`POST /api/kiosk/badge-tap` response body).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TapResponse {
    /// `clock_in` or `clock_out` (FR-2.1.2: one tap toggles).
    pub action: &'static str,
    pub first_name: String,
    /// Minutes after the scheduled start, shown when at least 1 (FR-2.1.6).
    pub minutes_late: Option<i64>,
    /// Length of the shift just closed, on clock-out (FR-2.2.2).
    pub duration_minutes: Option<i64>,
    pub shift_id: i64,
}

/// Everything the handler needs after a tap: the response and the events to push.
#[derive(Clone, Debug)]
pub struct TapResult {
    pub response: TapResponse,
    pub worker: Worker,
    /// The shift that is now open (clock-in) or was just closed (clock-out).
    pub shift: Shift,
    /// A forgotten shift that this tap auto-closed before clocking in (FR-2.5).
    pub auto_closed: Option<Shift>,
}

/// `ClockController` «control». Stateless; every method takes its inputs.
pub struct ClockController;

impl ClockController {
    /// Handles one badge tap at a kiosk (FR-2.1, FR-2.2, FR-2.4, FR-2.5).
    ///
    /// The decisions, in order (these are the four decisions of the basis-path
    /// test design, so V(G) = 5):
    ///
    /// 1. **D1** the kiosk serves another station than `station_id` → 403 `KIOSK_STATION_MISMATCH`
    /// 2. **D2** no active worker has this badge → 404 `UNKNOWN_BADGE` ("Unknown badge")
    /// 3. **D3** the worker has no open shift → clock in
    /// 4. **D4** the open shift is at most 16 h old → clock out;
    ///    otherwise auto-close it (clock-in + 8 h) and clock in
    ///
    /// All of it runs in one transaction with the worker row locked, so two
    /// taps of the same badge can never both clock in (NFR-3.1).
    pub async fn handle_badge_tap(
        db: &PgPool,
        kiosk: &KioskAuth,
        badge_id: &str,
        station_id: i64,
        now: DateTime<Utc>,
    ) -> AppResult<TapResult> {
        // D1: NFR-4.5, A2: a kiosk only clocks people in at its own station.
        if station_id != kiosk.station_id {
            return Err(AppError::forbidden(
                "KIOSK_STATION_MISMATCH",
                "This kiosk is not set up for that station.",
            ));
        }
        let mut tx = db.begin().await?;
        // D2: FR-2.1.1 unknown badge; FR-1.10 an inactive worker's badge is rejected.
        let Some(worker) =
            Worker::find_active_by_badge_for_update(&mut *tx, badge_id.trim()).await?
        else {
            return Err(AppError::not_found("UNKNOWN_BADGE", "Unknown badge"));
        };
        let result = match Shift::find_open_for_update(&mut tx, worker.id).await? {
            // D3: not on the floor → clock in.
            None => Self::clock_in(&mut tx, worker, station_id, now, None).await?,
            // D4: on the floor for at most 16 h → this tap clocks out.
            Some(open) if now - open.clock_in <= AUTO_CLOSE_AFTER => {
                Self::clock_out(&mut tx, worker, open, now).await?
            }
            // Open for more than 16 h → it was forgotten: auto-close it, then clock in.
            Some(open) => {
                let closed = Self::auto_close(&mut tx, &open, now).await?;
                Self::clock_in(&mut tx, worker, station_id, now, Some(closed)).await?
            }
        };
        tx.commit().await?;
        Ok(result)
    }

    /// Clock in (sequence diagram 7.1). Links the shift to the worker's
    /// scheduled shift at this station whose window `[start − 15 min, end]`
    /// contains `now` (FR-2.1.4); flags it late when more than 5 minutes after
    /// the start (FR-2.4). No match makes it a walk-in (FR-2.1.5). A scheduled
    /// shift already marked missed goes back to `scheduled` when attended late.
    async fn clock_in(
        tx: &mut PgConnection,
        worker: Worker,
        station_id: i64,
        now: DateTime<Utc>,
        auto_closed: Option<Shift>,
    ) -> AppResult<TapResult> {
        let slot = ScheduledSlot::find_match_for_update(tx, worker.id, station_id, now).await?;
        let (scheduled_id, is_late, minutes_late) = match &slot {
            Some(s) => {
                if s.state == "missed" {
                    ScheduledSlot::set_state(tx, s.id, "scheduled", now).await?;
                }
                (
                    Some(s.id),
                    is_late(s.starts_at, now),
                    minutes_late(s.starts_at, now),
                )
            }
            None => (None, false, None),
        };
        let shift =
            Shift::insert_clock_in(tx, worker.id, station_id, scheduled_id, now, is_late).await?;
        Ok(TapResult {
            response: TapResponse {
                action: "clock_in",
                first_name: worker.first_name.clone(),
                minutes_late,
                duration_minutes: None,
                shift_id: shift.id,
            },
            worker,
            shift,
            auto_closed,
        })
    }

    /// Clock out (sequence diagram 7.2): closes the open shift now, flags it
    /// early when more than 5 minutes before the linked scheduled end (FR-2.4),
    /// and marks that scheduled shift completed.
    async fn clock_out(
        tx: &mut PgConnection,
        worker: Worker,
        open: Shift,
        now: DateTime<Utc>,
    ) -> AppResult<TapResult> {
        let is_early = Self::finish_scheduled(tx, &open, now).await?;
        let shift = Shift::close(tx, open.id, now, "tap", None, None, is_early).await?;
        Ok(TapResult {
            response: TapResponse {
                action: "clock_out",
                first_name: worker.first_name.clone(),
                minutes_late: None,
                duration_minutes: shift.duration_minutes(),
                shift_id: shift.id,
            },
            worker,
            shift,
            auto_closed: None,
        })
    }

    /// FR-2.5: closes a forgotten shift at clock-in + 8 h and flags it `auto_closed`.
    async fn auto_close(
        tx: &mut PgConnection,
        open: &Shift,
        now: DateTime<Utc>,
    ) -> AppResult<Shift> {
        if let Some(id) = open.scheduled_shift_id {
            ScheduledSlot::set_state(tx, id, "completed", now).await?;
        }
        let clock_out = open.clock_in + AUTO_CLOSE_LENGTH;
        Ok(Shift::close(tx, open.id, clock_out, "auto", None, None, false).await?)
    }

    /// For a shift linked to a scheduled shift: marks the scheduled shift
    /// completed and returns whether `out` is early (FR-2.4).
    async fn finish_scheduled(
        tx: &mut PgConnection,
        open: &Shift,
        out: DateTime<Utc>,
    ) -> AppResult<bool> {
        let Some(id) = open.scheduled_shift_id else {
            return Ok(false);
        };
        let Some(slot) = ScheduledSlot::find_by_id(tx, id).await? else {
            return Ok(false);
        };
        ScheduledSlot::set_state(tx, id, "completed", out).await?;
        Ok(is_early(slot.ends_at, out))
    }

    /// Force Clock-Out (UC-15, FR-2.3): a supervisor closes a worker's open
    /// shift now, with a required reason.
    pub async fn force_close(
        db: &PgPool,
        shift_id: i64,
        reason: &str,
        supervisor_user_id: i64,
        now: DateTime<Utc>,
    ) -> AppResult<ShiftView> {
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(AppError::unprocessable(
                "REASON_REQUIRED",
                "Enter a reason for the forced clock-out.",
            ));
        }
        let mut tx = db.begin().await?;
        let open = Shift::find_by_id_for_update(&mut tx, shift_id)
            .await?
            .ok_or_else(|| AppError::not_found("NOT_FOUND", "Shift not found."))?;
        if open.clock_out.is_some() {
            return Err(AppError::conflict(
                "SHIFT_NOT_OPEN",
                "This worker has already clocked out.",
            ));
        }
        let is_early = Self::finish_scheduled(&mut tx, &open, now).await?;
        let shift = Shift::close(
            &mut tx,
            open.id,
            now,
            "forced",
            Some(reason),
            Some(supervisor_user_id),
            is_early,
        )
        .await?;
        tx.commit().await?;
        Ok(shift.view())
    }

    /// Nightly job (FR-2.5): auto-closes every shift open for more than 16 h.
    /// Returns the closed shifts. Each one runs in its own transaction.
    pub async fn auto_close_stale(db: &PgPool, now: DateTime<Utc>) -> AppResult<Vec<Shift>> {
        let mut closed = Vec::new();
        for id in Shift::open_ids_before(db, now - AUTO_CLOSE_AFTER).await? {
            let mut tx = db.begin().await?;
            if let Some(open) = Shift::find_by_id_for_update(&mut tx, id).await? {
                if open.clock_out.is_none() && now - open.clock_in > AUTO_CLOSE_AFTER {
                    closed.push(Self::auto_close(&mut tx, &open, now).await?);
                }
            }
            tx.commit().await?;
        }
        Ok(closed)
    }

    /// Every-minute job (FR-2.4.1): marks scheduled shifts missed 15 minutes
    /// after their start when nobody clocked in. Returns their IDs.
    pub async fn mark_missed(db: &PgPool, now: DateTime<Utc>) -> AppResult<Vec<i64>> {
        Ok(ScheduledSlot::mark_missed(db, now).await?)
    }
}

/// FR-2.4: late when the clock-in is more than 5 minutes after the start.
pub fn is_late(starts_at: DateTime<Utc>, clock_in: DateTime<Utc>) -> bool {
    clock_in > starts_at + GRACE
}

/// FR-2.4: early when the clock-out is more than 5 minutes before the end.
pub fn is_early(ends_at: DateTime<Utc>, clock_out: DateTime<Utc>) -> bool {
    clock_out < ends_at - GRACE
}

/// FR-2.1.6: whole minutes after the scheduled start, or `None` when not
/// at least one minute late.
pub fn minutes_late(starts_at: DateTime<Utc>, clock_in: DateTime<Utc>) -> Option<i64> {
    let minutes = (clock_in - starts_at).num_minutes();
    (minutes >= 1).then_some(minutes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(h: u32, m: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 7, h, m, s).unwrap()
    }

    #[test]
    fn late_only_after_five_minutes() {
        let start = at(14, 0, 0);
        assert!(!is_late(start, at(14, 5, 0)));
        assert!(is_late(start, at(14, 5, 1)));
        assert!(!is_late(start, at(13, 45, 0)));
    }

    #[test]
    fn early_only_more_than_five_minutes_before_the_end() {
        let end = at(22, 0, 0);
        assert!(is_early(end, at(21, 54, 59)));
        assert!(!is_early(end, at(21, 55, 0)));
        assert!(!is_early(end, at(22, 30, 0)));
    }

    #[test]
    fn minutes_late_shown_from_one_minute() {
        let start = at(14, 0, 0);
        assert_eq!(minutes_late(start, at(13, 50, 0)), None);
        assert_eq!(minutes_late(start, at(14, 0, 59)), None);
        assert_eq!(minutes_late(start, at(14, 1, 0)), Some(1));
        assert_eq!(minutes_late(start, at(14, 6, 0)), Some(6));
    }
}
