//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! `RosterController` «control»: View Live Roster (UC-14; FR-6.1, FR-6.2).
//! The screen stays current because every clock event is pushed on the
//! `floor:global` room and the page refetches (NFR-2.2).

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use sqlx::PgPool;

use crate::{entity::live_roster::LiveRoster, error::AppResult};

/// `RosterController` «control». Stateless.
pub struct RosterController;

impl RosterController {
    /// Who is on the floor now, plus the on-floor, open-shift and missed-today counts.
    pub async fn get_roster(db: &PgPool, now: DateTime<Utc>, tz: Tz) -> AppResult<LiveRoster> {
        Ok(LiveRoster::load(db, now, tz).await?)
    }
}
