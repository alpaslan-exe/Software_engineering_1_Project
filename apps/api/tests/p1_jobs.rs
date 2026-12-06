//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! The two background jobs: the missed-shift marker (FR-2.4.1) and the
//! nightly auto-close (FR-2.5).

mod p1_support;

use chrono::Duration;
use p1_support::{fixture, local, mon, open_shift, scheduled_state};
use shiftdeck_api::{control::clock_controller::ClockController, entity::shift::Shift};
use sqlx::PgPool;

#[sqlx::test]
async fn shift_becomes_missed_fifteen_minutes_after_start(db: PgPool) {
    let f = fixture(&db).await;
    // 09:15 exactly: not yet missed.
    assert!(ClockController::mark_missed(&db, mon(9, 15))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(scheduled_state(&db, f.scheduled).await, "scheduled");
    // 09:16: missed.
    assert_eq!(
        ClockController::mark_missed(&db, mon(9, 16)).await.unwrap(),
        vec![f.scheduled]
    );
    assert_eq!(scheduled_state(&db, f.scheduled).await, "missed");
    // Running again changes nothing.
    assert!(ClockController::mark_missed(&db, mon(9, 30))
        .await
        .unwrap()
        .is_empty());
}

#[sqlx::test]
async fn attended_shift_is_never_marked_missed(db: PgPool) {
    let f = fixture(&db).await;
    open_shift(&db, f.ana, f.pack, Some(f.scheduled), mon(9, 0)).await;
    assert!(ClockController::mark_missed(&db, mon(10, 0))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(scheduled_state(&db, f.scheduled).await, "scheduled");
}

#[sqlx::test]
async fn nightly_job_closes_only_shifts_open_more_than_16_hours(db: PgPool) {
    let f = fixture(&db).await;
    let now = local(8, 3, 0, 0);
    let stale = open_shift(
        &db,
        f.ana,
        f.pack,
        None,
        now - Duration::hours(16) - Duration::seconds(1),
    )
    .await;
    let fresh = open_shift(&db, f.bo, f.pack, None, now - Duration::hours(16)).await;

    let closed = ClockController::auto_close_stale(&db, now).await.unwrap();
    assert_eq!(closed.iter().map(|s| s.id).collect::<Vec<_>>(), vec![stale]);

    let s = Shift::find_by_id(&db, stale).await.unwrap().unwrap();
    assert_eq!(s.clock_out, Some(s.clock_in + Duration::hours(8)));
    assert!(s.is_auto_closed);
    assert!(Shift::find_by_id(&db, fresh)
        .await
        .unwrap()
        .unwrap()
        .clock_out
        .is_none());
    // Running again changes nothing.
    assert!(ClockController::auto_close_stale(&db, now)
        .await
        .unwrap()
        .is_empty());
}
