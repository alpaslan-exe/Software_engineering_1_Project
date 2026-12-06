//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! `Kiosk` entity (table `kiosks`): a badge-reader station that authenticates
//! with its own key (NFR-4.5). The key itself is checked by the `KioskAuth`
//! extractor; this file holds what the kiosk page shows about itself.

use serde::Serialize;
use sqlx::PgExecutor;

/// `GET /api/kiosk/me`: the kiosk and the station it serves (A2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct KioskView {
    pub kiosk_id: i64,
    pub station_id: i64,
    pub station_code: String,
    pub station_name: String,
}

impl KioskView {
    pub async fn find<'e>(
        ex: impl PgExecutor<'e>,
        kiosk_id: i64,
    ) -> Result<Option<KioskView>, sqlx::Error> {
        sqlx::query_as::<_, KioskView>(
            "SELECT k.id AS kiosk_id, s.id AS station_id, s.code AS station_code, s.name AS station_name
               FROM kiosks k JOIN stations s ON s.id = k.station_id
              WHERE k.id = $1",
        )
        .bind(kiosk_id)
        .fetch_optional(ex)
        .await
    }
}
