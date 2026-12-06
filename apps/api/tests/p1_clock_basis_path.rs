//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Basis-path tests for `ClockController.handleBadgeTap()` (Step 3 brief
//! §3.2.2). The flow graph has 4 decisions (D1 station, D2 badge, D3 open
//! shift, D4 age ≤ 16 h), so V(G) = 5 and five independent paths. The graph
//! and the path list are in `docs/testing/basis-path-handle-badge-tap.md`.

mod p1_support;

use axum::http::StatusCode;
use chrono::Duration;
use p1_support::{fixture, local, mon, open_shift, shift_count};
use shiftdeck_api::{control::clock_controller::ClockController, entity::shift::Shift};
use sqlx::PgPool;

/// Path 1: D1 true → 403 KIOSK_STATION_MISMATCH.
#[sqlx::test]
async fn bp_c_01_station_mismatch(db: PgPool) {
    let f = fixture(&db).await;
    let err = ClockController::handle_badge_tap(&db, &f.kiosk, "B1001", f.recv, mon(9, 0))
        .await
        .unwrap_err();
    assert_eq!(
        (err.status, err.code),
        (StatusCode::FORBIDDEN, "KIOSK_STATION_MISMATCH")
    );
}

/// Path 2: D1 false, D2 true → 404 UNKNOWN_BADGE.
#[sqlx::test]
async fn bp_c_02_unknown_badge(db: PgPool) {
    let f = fixture(&db).await;
    let err = ClockController::handle_badge_tap(&db, &f.kiosk, "NOPE", f.pack, mon(9, 0))
        .await
        .unwrap_err();
    assert_eq!(
        (err.status, err.code),
        (StatusCode::NOT_FOUND, "UNKNOWN_BADGE")
    );
}

/// Path 3: D1 false, D2 false, D3 no open shift → clock in.
#[sqlx::test]
async fn bp_c_03_no_open_shift_clocks_in(db: PgPool) {
    let f = fixture(&db).await;
    let r = ClockController::handle_badge_tap(&db, &f.kiosk, "B1001", f.pack, mon(9, 0))
        .await
        .unwrap();
    assert_eq!(r.response.action, "clock_in");
    assert!(r.auto_closed.is_none());
    assert_eq!(shift_count(&db).await, 1);
}

/// Path 4: D3 open shift, D4 age ≤ 16 h → clock out.
#[sqlx::test]
async fn bp_c_04_recent_open_shift_clocks_out(db: PgPool) {
    let f = fixture(&db).await;
    let id = open_shift(&db, f.ana, f.pack, Some(f.scheduled), mon(9, 0)).await;
    let r = ClockController::handle_badge_tap(&db, &f.kiosk, "B1001", f.pack, mon(17, 0))
        .await
        .unwrap();
    assert_eq!((r.response.action, r.response.shift_id), ("clock_out", id));
    assert_eq!(r.response.duration_minutes, Some(480));
}

/// Path 5: D3 open shift, D4 age > 16 h → auto-close, then clock in.
#[sqlx::test]
async fn bp_c_05_stale_open_shift_is_auto_closed_then_clocks_in(db: PgPool) {
    let f = fixture(&db).await;
    let opened = local(5, 9, 0, 0);
    let old = open_shift(&db, f.ana, f.pack, None, opened).await;
    let r = ClockController::handle_badge_tap(&db, &f.kiosk, "B1001", f.pack, mon(9, 0))
        .await
        .unwrap();
    assert_eq!(r.response.action, "clock_in");
    let closed = Shift::find_by_id(&db, old).await.unwrap().unwrap();
    assert_eq!(closed.clock_out, Some(opened + Duration::hours(8)));
    assert!(closed.is_auto_closed);
    assert_eq!(shift_count(&db).await, 2);
}
