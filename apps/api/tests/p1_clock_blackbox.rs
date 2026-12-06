//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Black-box tests for `ClockController.handleBadgeTap()` (Step 3 brief
//! §3.2.1): equivalence classes and boundary values. The test design, with
//! the classes each test covers, is in `docs/testing/clock-controller-blackbox.md`.
//!
//! The two kiosk-key cases go through `POST /api/kiosk/badge-tap`, because the
//! key is checked at the boundary before the controller runs. Every other case
//! calls the controller with a fixed `now`, so a tap can land exactly on a
//! boundary (e.g. 16 h 00 min 00 s after a clock-in).

mod common;
mod p1_support;

use axum::http::StatusCode;
use chrono::{DateTime, Duration, Utc};
use p1_support::{
    fixture, http_tap, local, mon, open_shift, scheduled_state, shift_count, Fixture, KIOSK_KEY,
};
use serde_json::json;
use shiftdeck_api::{
    control::clock_controller::{ClockController, TapResult},
    entity::shift::Shift,
    error::AppError,
};
use sqlx::PgPool;

async fn tap(
    db: &PgPool,
    f: &Fixture,
    badge: &str,
    now: DateTime<Utc>,
) -> Result<TapResult, AppError> {
    ClockController::handle_badge_tap(db, &f.kiosk, badge, f.pack, now).await
}

async fn shift(db: &PgPool, id: i64) -> Shift {
    Shift::find_by_id(db, id).await.unwrap().unwrap()
}

/// Asserts a linked clock-in with the given late flag and minutes late.
async fn assert_linked_clock_in(
    db: &PgPool,
    f: &Fixture,
    r: &TapResult,
    late: bool,
    minutes: Option<i64>,
) {
    assert_eq!(r.response.action, "clock_in");
    assert_eq!(r.response.minutes_late, minutes);
    let s = shift(db, r.response.shift_id).await;
    assert_eq!(s.scheduled_shift_id, Some(f.scheduled));
    assert!(!s.is_walk_in);
    assert_eq!(s.is_late, late);
}

/// Asserts a walk-in clock-in (no scheduled shift linked).
async fn assert_walk_in(db: &PgPool, r: &TapResult) {
    assert_eq!(r.response.action, "clock_in");
    assert_eq!(r.response.minutes_late, None);
    let s = shift(db, r.response.shift_id).await;
    assert_eq!(s.scheduled_shift_id, None);
    assert!(s.is_walk_in);
}

#[sqlx::test]
async fn bb_01_walk_in_clock_in_with_no_scheduled_shift(db: PgPool) {
    let f = fixture(&db).await;
    let r = tap(&db, &f, "B1001", local(8, 10, 0, 0)).await.unwrap();
    assert_eq!(r.response.first_name, "Ana");
    assert_walk_in(&db, &r).await;
    let s = shift(&db, r.response.shift_id).await;
    assert_eq!((s.station_id, s.clock_out), (f.pack, None));
}

#[sqlx::test]
async fn bb_02_missing_kiosk_key_is_rejected(db: PgPool) {
    let f = fixture(&db).await;
    let t = common::TestApp::new(db.clone());
    let (status, body) = http_tap(
        &t.app,
        None,
        json!({"badgeId": "B1001", "stationId": f.pack}),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "INVALID_KIOSK_KEY");
    assert_eq!(shift_count(&db).await, 0);
}

#[sqlx::test]
async fn bb_03_unknown_kiosk_key_is_rejected(db: PgPool) {
    let f = fixture(&db).await;
    let t = common::TestApp::new(db.clone());
    let (status, body) = http_tap(
        &t.app,
        Some("wrong-key"),
        json!({"badgeId": "B1001", "stationId": f.pack}),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "INVALID_KIOSK_KEY");
    assert_eq!(shift_count(&db).await, 0);
}

#[sqlx::test]
async fn bb_04_station_of_another_kiosk_is_rejected(db: PgPool) {
    let f = fixture(&db).await;
    let err = ClockController::handle_badge_tap(&db, &f.kiosk, "B1001", f.recv, mon(9, 0))
        .await
        .unwrap_err();
    assert_eq!(
        (err.status, err.code),
        (StatusCode::FORBIDDEN, "KIOSK_STATION_MISMATCH")
    );
    assert_eq!(shift_count(&db).await, 0);
}

#[sqlx::test]
async fn bb_05_unknown_badge_is_rejected(db: PgPool) {
    let f = fixture(&db).await;
    let err = tap(&db, &f, "B9999", mon(9, 0)).await.unwrap_err();
    assert_eq!(
        (err.status, err.code),
        (StatusCode::NOT_FOUND, "UNKNOWN_BADGE")
    );
    assert_eq!(err.message, "Unknown badge");
    assert_eq!(shift_count(&db).await, 0);
}

#[sqlx::test]
async fn bb_06_inactive_worker_badge_is_rejected(db: PgPool) {
    let f = fixture(&db).await;
    let err = tap(&db, &f, "B1002", mon(9, 0)).await.unwrap_err();
    assert_eq!(
        (err.status, err.code),
        (StatusCode::NOT_FOUND, "UNKNOWN_BADGE")
    );
    assert_eq!(shift_count(&db).await, 0);
}

#[sqlx::test]
async fn bb_07_sixteen_minutes_before_start_is_a_walk_in(db: PgPool) {
    let f = fixture(&db).await;
    let r = tap(&db, &f, "B1001", mon(8, 44)).await.unwrap();
    assert_walk_in(&db, &r).await;
}

#[sqlx::test]
async fn bb_08_fifteen_minutes_before_start_links_on_time(db: PgPool) {
    let f = fixture(&db).await;
    let r = tap(&db, &f, "B1001", mon(8, 45)).await.unwrap();
    assert_linked_clock_in(&db, &f, &r, false, None).await;
}

#[sqlx::test]
async fn bb_09_five_minutes_after_start_is_not_late(db: PgPool) {
    let f = fixture(&db).await;
    let r = tap(&db, &f, "B1001", mon(9, 5)).await.unwrap();
    assert_linked_clock_in(&db, &f, &r, false, Some(5)).await;
}

#[sqlx::test]
async fn bb_10_six_minutes_after_start_is_late(db: PgPool) {
    let f = fixture(&db).await;
    let r = tap(&db, &f, "B1001", mon(9, 6)).await.unwrap();
    assert_linked_clock_in(&db, &f, &r, true, Some(6)).await;
}

#[sqlx::test]
async fn bb_11_clock_in_at_the_scheduled_end_still_links(db: PgPool) {
    let f = fixture(&db).await;
    let r = tap(&db, &f, "B1001", mon(17, 0)).await.unwrap();
    assert_linked_clock_in(&db, &f, &r, true, Some(480)).await;
}

#[sqlx::test]
async fn bb_12_one_minute_after_the_end_is_a_walk_in(db: PgPool) {
    let f = fixture(&db).await;
    let r = tap(&db, &f, "B1001", mon(17, 1)).await.unwrap();
    assert_walk_in(&db, &r).await;
}

#[sqlx::test]
async fn bb_13_open_exactly_16_hours_clocks_out(db: PgPool) {
    let f = fixture(&db).await;
    let opened = local(6, 18, 0, 0);
    let id = open_shift(&db, f.ana, f.pack, None, opened).await;
    let r = tap(&db, &f, "B1001", opened + Duration::hours(16))
        .await
        .unwrap();
    assert_eq!(r.response.action, "clock_out");
    assert_eq!(r.response.shift_id, id);
    assert_eq!(r.response.duration_minutes, Some(960));
    let s = shift(&db, id).await;
    assert_eq!(s.close_kind.as_deref(), Some("tap"));
    assert!(!s.is_auto_closed);
}

#[sqlx::test]
async fn bb_14_open_16_hours_and_1_second_auto_closes_then_clocks_in(db: PgPool) {
    let f = fixture(&db).await;
    let opened = local(6, 18, 0, 0);
    let old = open_shift(&db, f.ana, f.pack, None, opened).await;
    let now = opened + Duration::hours(16) + Duration::seconds(1);
    let r = tap(&db, &f, "B1001", now).await.unwrap();

    let closed = shift(&db, old).await;
    assert_eq!(closed.clock_out, Some(opened + Duration::hours(8)));
    assert!(closed.is_auto_closed);
    assert_eq!(closed.close_kind.as_deref(), Some("auto"));
    assert_eq!(r.auto_closed.as_ref().map(|s| s.id), Some(old));
    // The new clock-in at 10:00:01 falls in the 09:00 shift's window: linked and late.
    assert_linked_clock_in(&db, &f, &r, true, Some(60)).await;
}

#[sqlx::test]
async fn bb_15_clock_out_six_minutes_before_end_is_early(db: PgPool) {
    let f = fixture(&db).await;
    let id = open_shift(&db, f.ana, f.pack, Some(f.scheduled), mon(9, 0)).await;
    let r = tap(&db, &f, "B1001", mon(16, 54)).await.unwrap();
    assert_eq!(r.response.action, "clock_out");
    assert_eq!(r.response.duration_minutes, Some(474));
    assert!(shift(&db, id).await.is_early);
    assert_eq!(scheduled_state(&db, f.scheduled).await, "completed");
}

#[sqlx::test]
async fn bb_16_clock_out_five_minutes_before_end_is_not_early(db: PgPool) {
    let f = fixture(&db).await;
    let id = open_shift(&db, f.ana, f.pack, Some(f.scheduled), mon(9, 0)).await;
    let r = tap(&db, &f, "B1001", mon(16, 55)).await.unwrap();
    assert_eq!(r.response.action, "clock_out");
    assert_eq!(r.response.duration_minutes, Some(475));
    assert!(!shift(&db, id).await.is_early);
    assert_eq!(scheduled_state(&db, f.scheduled).await, "completed");
}

#[sqlx::test]
async fn bb_17_missed_shift_links_when_the_worker_arrives_late(db: PgPool) {
    let f = fixture(&db).await;
    sqlx::query("UPDATE scheduled_shifts SET state = 'missed' WHERE id = $1")
        .bind(f.scheduled)
        .execute(&db)
        .await
        .unwrap();
    let r = tap(&db, &f, "B1001", mon(9, 20)).await.unwrap();
    assert_linked_clock_in(&db, &f, &r, true, Some(20)).await;
    assert_eq!(scheduled_state(&db, f.scheduled).await, "scheduled");
}

/// The happy path through the real endpoint with a valid key (sanity check of the wiring).
#[sqlx::test]
async fn endpoint_with_valid_key_clocks_in(db: PgPool) {
    let f = fixture(&db).await;
    let t = common::TestApp::new(db.clone());
    let (status, body) = http_tap(
        &t.app,
        Some(KIOSK_KEY),
        json!({"badgeId": "B1001", "stationId": f.pack}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["action"], "clock_in");
    assert_eq!(body["firstName"], "Ana");
    assert_eq!(shift_count(&db).await, 1);
}
