//! Author: Yaseen (P3 Worker self-service & swaps)
//! Entity: Availability (table `availability`, FR-3.6). Times are local "HH:MM" on the wire.

use chrono::NaiveTime;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

/// serde adapter: NaiveTime <-> "HH:MM" (also accepts "HH:MM:SS" on input).
pub mod hhmm {
    use chrono::NaiveTime;
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(t: &NaiveTime, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&t.format("%H:%M").to_string())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<NaiveTime, D::Error> {
        let raw = String::deserialize(d)?;
        NaiveTime::parse_from_str(&raw, "%H:%M")
            .or_else(|_| NaiveTime::parse_from_str(&raw, "%H:%M:%S"))
            .map_err(|_| D::Error::custom("time must look like HH:MM"))
    }
}

/// One availability window as returned by the API.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Availability {
    pub id: i64,
    /// ISO weekday, 1 = Monday (A6).
    pub weekday: i16,
    #[serde(with = "hhmm")]
    pub start_time: NaiveTime,
    #[serde(with = "hhmm")]
    pub end_time: NaiveTime,
    /// `preferred`, `available` or `unavailable`.
    pub preference: String,
}

/// One availability window as sent by the client (PUT /api/me/availability).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityInput {
    pub weekday: i16,
    #[serde(with = "hhmm")]
    pub start_time: NaiveTime,
    #[serde(with = "hhmm")]
    pub end_time: NaiveTime,
    pub preference: String,
}

/// All windows of a worker, ordered by weekday then start time.
pub async fn list(
    conn: &mut PgConnection,
    worker_id: i64,
) -> Result<Vec<Availability>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, weekday, start_time, end_time, preference FROM availability \
         WHERE worker_id = $1 ORDER BY weekday, start_time, id",
    )
    .bind(worker_id)
    .fetch_all(&mut *conn)
    .await
}

/// Deletes every window of the worker.
pub async fn delete_all(conn: &mut PgConnection, worker_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM availability WHERE worker_id = $1")
        .bind(worker_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Inserts one window.
pub async fn insert(
    conn: &mut PgConnection,
    worker_id: i64,
    w: &AvailabilityInput,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO availability (worker_id, weekday, start_time, end_time, preference) VALUES ($1, $2, $3, $4, $5)")
        .bind(worker_id)
        .bind(w.weekday)
        .bind(w.start_time)
        .bind(w.end_time)
        .bind(&w.preference)
        .execute(&mut *conn)
        .await?;
    Ok(())
}
