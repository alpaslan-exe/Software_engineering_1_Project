//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! `Station` entity (table `stations`): a work area with a kiosk. Stations are
//! seeded at setup (A4); there is no station editor in the MVP.

use serde::Serialize;
use sqlx::PgExecutor;

/// One row of `stations`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Station {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub zone: String,
}

impl Station {
    pub async fn find_by_id<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
    ) -> Result<Option<Station>, sqlx::Error> {
        sqlx::query_as::<_, Station>("SELECT id, code, name, zone FROM stations WHERE id = $1")
            .bind(id)
            .fetch_optional(ex)
            .await
    }
}
