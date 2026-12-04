//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Integration tests for View Live Roster (UC-14; FR-6.1, FR-6.2), Force
//! Clock-Out (UC-15; FR-2.3) and `GET /api/kiosk/me` (NFR-4.5).

mod common;
mod p1_support;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use chrono::{Duration, Utc};
use common::{user, TestApp};
use http_body_util::BodyExt;
use p1_support::{fixture, open_shift, scheduled_shift, KIOSK_KEY};
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;

#[sqlx::test]
async fn roster_lists_who_is_on_the_floor_with_counts(db: PgPool) {
    let f = fixture(&db).await;
    let t = TestApp::new(db.clone());
    user(&db, "super", "supervisor").await;
    let s = t.login("super", "super").await;
    let shift = open_shift(&db, f.ana, f.pack, None, Utc::now() - Duration::hours(1)).await;

    let run: i64 = sqlx::query_scalar("SELECT run_id FROM scheduled_shifts WHERE id = $1")
        .bind(f.scheduled)
        .fetch_one(&db)
        .await
        .unwrap();
    // One open (unclaimed) shift tomorrow.
    let tomorrow = Utc::now() + Duration::days(1);
    sqlx::query(
        "INSERT INTO scheduled_shifts (run_id, station_id, worker_id, starts_at, ends_at, state)
         VALUES ($1, $2, NULL, $3, $4, 'open')",
    )
    .bind(run)
    .bind(f.pack)
    .bind(tomorrow)
    .bind(tomorrow + Duration::hours(4))
    .execute(&db)
    .await
    .unwrap();
    // A shift for Bo that started 20 minutes ago with no clock-in: missed today.
    // (Bo is inactive, which does not matter for the count.)
    scheduled_shift(
        &db,
        run,
        f.pack,
        f.bo,
        Utc::now() - Duration::hours(1),
        Utc::now() + Duration::hours(3),
    )
    .await;

    let res = t.get("/api/roster", &s).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    let floor = res.body["onFloor"].as_array().unwrap();
    assert_eq!(floor.len(), 1);
    assert_eq!(floor[0]["shiftId"], shift);
    assert_eq!(floor[0]["firstName"], "Ana");
    assert_eq!(floor[0]["stationName"], "Packing");
    assert_eq!(
        res.body["counts"],
        json!({"onFloor": 1, "openShiftsUnclaimed": 1, "missedToday": 1})
    );
}

#[sqlx::test]
async fn roster_is_for_supervisors_and_managers_only(db: PgPool) {
    fixture(&db).await;
    let t = TestApp::new(db.clone());
    user(&db, "worker1", "worker").await;
    user(&db, "boss", "manager").await;
    let w = t.login("worker1", "worker1").await;
    let m = t.login("boss", "boss").await;
    let res = t.get("/api/roster", &w).await;
    assert_eq!(
        (res.status, res.code()),
        (StatusCode::FORBIDDEN, "NOT_AUTHORIZED")
    );
    assert_eq!(res.body["error"]["message"], "Not authorized");
    assert_eq!(t.get("/api/roster", &m).await.status, StatusCode::OK);
}

#[sqlx::test]
async fn supervisor_force_closes_an_open_shift_with_a_reason(db: PgPool) {
    let f = fixture(&db).await;
    let t = TestApp::new(db.clone());
    let sup = user(&db, "super", "supervisor").await;
    let s = t.login("super", "super").await;
    let shift = open_shift(&db, f.ana, f.pack, None, Utc::now() - Duration::hours(2)).await;

    let res = t
        .post(
            &format!("/api/shifts/{shift}/force-close"),
            &s,
            json!({"reason": "Forgot to tap out"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["closeKind"], "forced");
    assert_eq!(res.body["closeReason"], "Forgot to tap out");
    assert_eq!(res.body["durationMinutes"], 120);
    assert!(res.body["flags"]
        .as_array()
        .unwrap()
        .contains(&json!("forced")));
    let closed_by: Option<i64> = sqlx::query_scalar("SELECT closed_by FROM shifts WHERE id = $1")
        .bind(shift)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(closed_by, Some(sup));

    // Closing it again: already clocked out.
    let again = t
        .post(
            &format!("/api/shifts/{shift}/force-close"),
            &s,
            json!({"reason": "again"}),
        )
        .await;
    assert_eq!(
        (again.status, again.code()),
        (StatusCode::CONFLICT, "SHIFT_NOT_OPEN")
    );
}

#[sqlx::test]
async fn force_close_needs_a_reason_and_a_supervisor(db: PgPool) {
    let f = fixture(&db).await;
    let t = TestApp::new(db.clone());
    user(&db, "super", "supervisor").await;
    user(&db, "boss", "manager").await;
    let s = t.login("super", "super").await;
    let m = t.login("boss", "boss").await;
    let shift = open_shift(&db, f.ana, f.pack, None, Utc::now() - Duration::hours(1)).await;
    let uri = format!("/api/shifts/{shift}/force-close");

    let blank = t.post(&uri, &s, json!({"reason": "   "})).await;
    assert_eq!(
        (blank.status, blank.code()),
        (StatusCode::UNPROCESSABLE_ENTITY, "REASON_REQUIRED")
    );
    let manager = t.post(&uri, &m, json!({"reason": "x"})).await;
    assert_eq!(
        (manager.status, manager.code()),
        (StatusCode::FORBIDDEN, "NOT_AUTHORIZED")
    );
    let missing = t
        .post("/api/shifts/999999/force-close", &s, json!({"reason": "x"}))
        .await;
    assert_eq!(
        (missing.status, missing.code()),
        (StatusCode::NOT_FOUND, "NOT_FOUND")
    );
}

#[sqlx::test]
async fn kiosk_me_names_its_station(db: PgPool) {
    let f = fixture(&db).await;
    let t = TestApp::new(db.clone());
    let req = |key: Option<&str>| {
        let mut r = Request::get("/api/kiosk/me");
        if let Some(k) = key {
            r = r.header("x-kiosk-key", k);
        }
        r.body(Body::empty()).unwrap()
    };
    let res = t.app.clone().oneshot(req(Some(KIOSK_KEY))).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(
        body,
        json!({"kioskId": f.kiosk.kiosk_id, "stationId": f.pack, "stationCode": "PACK", "stationName": "Packing"})
    );
    let bad = t.app.clone().oneshot(req(Some("nope"))).await.unwrap();
    assert_eq!(bad.status(), StatusCode::UNAUTHORIZED);
}
