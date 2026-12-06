//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Shared fixture for the P1 tests (black-box, basis-path, roster):
//! station PACK with kiosk K1, station RECV, worker Ana (B1001, active),
//! worker Bo (B1002, inactive) and a published scheduled shift for Ana at PACK
//! on Mon 2026-12-07, 09:00–17:00 America/Detroit (14:00–22:00 UTC).

#![allow(dead_code)]

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    Router,
};
use chrono::{DateTime, TimeZone, Utc};
use chrono_tz::America::Detroit;
use http_body_util::BodyExt;
use serde_json::Value;
use shiftdeck_api::{boundary::http::extract::KioskAuth, control::auth_controller::hash_token};
use sqlx::PgPool;
use tower::ServiceExt;

pub const KIOSK_KEY: &str = "test-kiosk-pack";

pub struct Fixture {
    pub pack: i64,
    pub recv: i64,
    pub kiosk: KioskAuth,
    pub ana: i64,
    pub bo: i64,
    /// Ana's scheduled shift, Mon 2026-12-07 09:00–17:00 local.
    pub scheduled: i64,
}

/// A local (America/Detroit) time on the given December 2026 day, as UTC.
pub fn local(day: u32, h: u32, m: u32, s: u32) -> DateTime<Utc> {
    Detroit
        .with_ymd_and_hms(2026, 12, day, h, m, s)
        .unwrap()
        .with_timezone(&Utc)
}

/// Mon 2026-12-07 at a local time.
pub fn mon(h: u32, m: u32) -> DateTime<Utc> {
    local(7, h, m, 0)
}

pub async fn fixture(db: &PgPool) -> Fixture {
    let pack: i64 = scalar(
        db,
        "INSERT INTO stations (code, name) VALUES ('PACK', 'Packing') RETURNING id",
    )
    .await;
    let recv: i64 = scalar(
        db,
        "INSERT INTO stations (code, name) VALUES ('RECV', 'Receiving') RETURNING id",
    )
    .await;
    let kiosk_id: i64 = sqlx::query_scalar(
        "INSERT INTO kiosks (station_id, name, key_hash) VALUES ($1, 'K1', $2) RETURNING id",
    )
    .bind(pack)
    .bind(hash_token(KIOSK_KEY))
    .fetch_one(db)
    .await
    .unwrap();
    let ana = worker(db, "Ana", "B1001", true).await;
    let bo = worker(db, "Bo", "B1002", false).await;

    let template: i64 = scalar(
        db,
        "INSERT INTO demand_templates (name, effective_from, effective_to)
         VALUES ('Standard week', '2026-11-30', '2027-03-01') RETURNING id",
    )
    .await;
    let run: i64 = sqlx::query_scalar(
        "INSERT INTO schedule_runs (template_id, week_start, state, inputs_hash, published_at)
         VALUES ($1, '2026-12-07', 'published', 'test', now()) RETURNING id",
    )
    .bind(template)
    .fetch_one(db)
    .await
    .unwrap();
    let scheduled = scheduled_shift(db, run, pack, ana, mon(9, 0), mon(17, 0)).await;
    Fixture {
        pack,
        recv,
        kiosk: KioskAuth {
            kiosk_id,
            station_id: pack,
        },
        ana,
        bo,
        scheduled,
    }
}

pub async fn scheduled_shift(
    db: &PgPool,
    run: i64,
    station: i64,
    worker: i64,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO scheduled_shifts (run_id, station_id, worker_id, starts_at, ends_at)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(run)
    .bind(station)
    .bind(worker)
    .bind(starts_at)
    .bind(ends_at)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn worker(db: &PgPool, first: &str, badge: &str, active: bool) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO workers (first_name, last_name, email, badge_id, active, weekly_hour_cap)
         VALUES ($1, 'Test', $2, $3, $4, 40) RETURNING id",
    )
    .bind(first)
    .bind(format!("{}@example.com", first.to_lowercase()))
    .bind(badge)
    .bind(active)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn scalar(db: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

/// Opens a shift directly (the state before a clock-out test).
pub async fn open_shift(
    db: &PgPool,
    worker: i64,
    station: i64,
    scheduled: Option<i64>,
    clock_in: DateTime<Utc>,
) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO shifts (worker_id, station_id, scheduled_shift_id, clock_in, is_walk_in)
         VALUES ($1, $2, $3, $4, $3 IS NULL) RETURNING id",
    )
    .bind(worker)
    .bind(station)
    .bind(scheduled)
    .bind(clock_in)
    .fetch_one(db)
    .await
    .unwrap()
}

/// Number of rows in `shifts`.
pub async fn shift_count(db: &PgPool) -> i64 {
    scalar(db, "SELECT COUNT(*) FROM shifts").await
}

/// State of a scheduled shift.
pub async fn scheduled_state(db: &PgPool, id: i64) -> String {
    sqlx::query_scalar("SELECT state FROM scheduled_shifts WHERE id = $1")
        .bind(id)
        .fetch_one(db)
        .await
        .unwrap()
}

/// Sends a badge tap through the HTTP endpoint with an optional kiosk key.
pub async fn http_tap(app: &Router, key: Option<&str>, body: Value) -> (StatusCode, Value) {
    let mut req =
        Request::post("/api/kiosk/badge-tap").header(header::CONTENT_TYPE, "application/json");
    if let Some(k) = key {
        req = req.header("x-kiosk-key", k);
    }
    let res = app
        .clone()
        .oneshot(req.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}
