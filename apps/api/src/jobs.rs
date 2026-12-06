//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Background jobs started by `main.rs`:
//!
//! - **Missed-shift marker** (FR-2.4.1), every minute: a scheduled shift with
//!   no clock-in 15 minutes after its start becomes `missed`.
//! - **Nightly auto-close** (FR-2.5), at 03:00 local time and once at start-up:
//!   every shift open for more than 16 h is closed at clock-in + 8 h.
//!
//! Both are safe to run any number of times. Changes are pushed on
//! `floor:global` so an open Live Roster refreshes.

use std::time::Duration as StdDuration;

use chrono::{DateTime, Days, NaiveTime, Utc};
use chrono_tz::Tz;
use serde_json::json;

use crate::{
    boundary::realtime::{Event, Room},
    control::clock_controller::ClockController,
    state::AppState,
};

/// Local time of the nightly auto-close run.
pub const NIGHTLY_AT: NaiveTime = match NaiveTime::from_hms_opt(3, 0, 0) {
    Some(t) => t,
    None => panic!("valid time"),
};

/// Starts both jobs on the Tokio runtime.
pub fn spawn(state: AppState) {
    let missed = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(StdDuration::from_secs(60));
        loop {
            tick.tick().await;
            run_missed_marker(&missed, Utc::now()).await;
        }
    });
    tokio::spawn(async move {
        run_auto_close(&state, Utc::now()).await;
        loop {
            let now = Utc::now();
            let wait = (next_run(now, state.cfg.org_tz) - now)
                .to_std()
                .unwrap_or(StdDuration::from_secs(60));
            tokio::time::sleep(wait).await;
            run_auto_close(&state, Utc::now()).await;
        }
    });
}

/// One run of the missed-shift marker. Returns how many shifts were marked.
pub async fn run_missed_marker(state: &AppState, now: DateTime<Utc>) -> usize {
    match ClockController::mark_missed(&state.db, now).await {
        Ok(ids) => {
            if !ids.is_empty() {
                tracing::info!(count = ids.len(), "marked scheduled shifts missed");
                state.hub.publish(
                    Room::FloorGlobal,
                    Event::new("roster.counts_changed", json!({})),
                );
            }
            ids.len()
        }
        Err(err) => {
            tracing::warn!(?err, "missed-shift marker failed");
            0
        }
    }
}

/// One run of the auto-close job. Returns how many shifts were closed.
pub async fn run_auto_close(state: &AppState, now: DateTime<Utc>) -> usize {
    match ClockController::auto_close_stale(&state.db, now).await {
        Ok(closed) => {
            for shift in &closed {
                state.hub.publish(
                    Room::FloorGlobal,
                    Event::new(
                        "shift.clocked_out",
                        json!({ "shiftId": shift.id, "workerId": shift.worker_id, "closeKind": "auto" }),
                    ),
                );
            }
            if !closed.is_empty() {
                tracing::info!(count = closed.len(), "auto-closed forgotten shifts");
            }
            closed.len()
        }
        Err(err) => {
            tracing::warn!(?err, "auto-close job failed");
            0
        }
    }
}

/// The next 03:00 in the organization's time zone after `now`.
pub fn next_run(now: DateTime<Utc>, tz: Tz) -> DateTime<Utc> {
    let local = now.with_timezone(&tz);
    let mut date = local.date_naive();
    loop {
        if let Some(at) = date.and_time(NIGHTLY_AT).and_local_timezone(tz).earliest() {
            let at = at.with_timezone(&Utc);
            if at > now {
                return at;
            }
        }
        date = date.checked_add_days(Days::new(1)).expect("date in range");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use chrono_tz::America::Detroit;

    #[test]
    fn next_run_is_the_coming_3am_local() {
        let at = |d, h, m| {
            Detroit
                .with_ymd_and_hms(2026, 12, d, h, m, 0)
                .unwrap()
                .with_timezone(&Utc)
        };
        assert_eq!(next_run(at(4, 14, 0), Detroit), at(5, 3, 0));
        assert_eq!(next_run(at(5, 2, 59), Detroit), at(5, 3, 0));
        assert_eq!(next_run(at(5, 3, 0), Detroit), at(6, 3, 0));
    }
}
