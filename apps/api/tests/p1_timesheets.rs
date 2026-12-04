//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Integration tests for View Timesheet (UC-21, FR-6.3) and Export
//! Timesheets to CSV (UC-20, FR-6.4).

mod common;
mod p1_support;

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use common::{user, TestApp};
use http_body_util::BodyExt;
use p1_support::{fixture, local, mon};
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;

/// Inserts a closed shift with the given flags.
#[allow(clippy::too_many_arguments)]
async fn closed_shift(
    db: &PgPool,
    worker: i64,
    station: i64,
    clock_in: chrono::DateTime<chrono::Utc>,
    clock_out: chrono::DateTime<chrono::Utc>,
    kind: &str,
    late: bool,
    walk_in: bool,
) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO shifts (worker_id, station_id, clock_in, clock_out, close_kind, is_late, is_walk_in, is_auto_closed)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $5 = 'auto') RETURNING id",
    )
    .bind(worker)
    .bind(station)
    .bind(clock_in)
    .bind(clock_out)
    .bind(kind)
    .bind(late)
    .bind(walk_in)
    .fetch_one(db)
    .await
    .unwrap()
}

#[sqlx::test]
async fn timesheet_lists_shifts_with_durations_flags_and_total(db: PgPool) {
    let f = fixture(&db).await;
    let t = TestApp::new(db.clone());
    user(&db, "super", "supervisor").await;
    let s = t.login("super", "super").await;
    let a = closed_shift(
        &db,
        f.ana,
        f.pack,
        mon(9, 6),
        mon(16, 54),
        "tap",
        true,
        false,
    )
    .await;
    let b = closed_shift(
        &db,
        f.ana,
        f.pack,
        local(8, 9, 0, 0),
        local(8, 13, 0, 0),
        "forced",
        false,
        true,
    )
    .await;
    // Outside the range: not listed.
    closed_shift(
        &db,
        f.ana,
        f.pack,
        local(1, 9, 0, 0),
        local(1, 17, 0, 0),
        "tap",
        false,
        false,
    )
    .await;

    let res = t
        .get(
            &format!(
                "/api/timesheets?workerId={}&from=2026-12-07&to=2026-12-13",
                f.ana
            ),
            &s,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(
        res.body["worker"],
        json!({"id": f.ana, "firstName": "Ana", "lastName": "Test", "badgeId": "B1001"})
    );
    let shifts = res.body["shifts"].as_array().unwrap();
    assert_eq!(shifts.len(), 2);
    assert_eq!(shifts[0]["id"], a);
    assert_eq!(shifts[0]["date"], "2026-12-07");
    assert_eq!(shifts[0]["stationName"], "Packing");
    assert_eq!(shifts[0]["durationMinutes"], 468);
    assert_eq!(shifts[0]["flags"], json!(["late"]));
    assert_eq!(shifts[1]["id"], b);
    assert_eq!(shifts[1]["flags"], json!(["walk_in", "forced"]));
    assert_eq!(res.body["totalMinutes"], 468 + 240);
}

#[sqlx::test]
async fn timesheet_checks_role_range_and_worker(db: PgPool) {
    let f = fixture(&db).await;
    let t = TestApp::new(db.clone());
    user(&db, "boss", "manager").await;
    user(&db, "worker1", "worker").await;
    let m = t.login("boss", "boss").await;
    let w = t.login("worker1", "worker1").await;
    let uri =
        |from: &str, to: &str| format!("/api/timesheets?workerId={}&from={from}&to={to}", f.ana);

    assert_eq!(
        t.get(&uri("2026-12-07", "2026-12-13"), &m).await.status,
        StatusCode::OK
    );
    let forbidden = t.get(&uri("2026-12-07", "2026-12-13"), &w).await;
    assert_eq!(
        (forbidden.status, forbidden.code()),
        (StatusCode::FORBIDDEN, "NOT_AUTHORIZED")
    );
    let backwards = t.get(&uri("2026-12-13", "2026-12-07"), &m).await;
    assert_eq!(
        (backwards.status, backwards.code()),
        (StatusCode::UNPROCESSABLE_ENTITY, "END_BEFORE_START")
    );
    let missing = t
        .get(
            "/api/timesheets?workerId=999999&from=2026-12-07&to=2026-12-13",
            &m,
        )
        .await;
    assert_eq!(
        (missing.status, missing.code()),
        (StatusCode::NOT_FOUND, "NOT_FOUND")
    );
}

#[sqlx::test]
async fn manager_exports_closed_shifts_as_csv(db: PgPool) {
    let f = fixture(&db).await;
    let t = TestApp::new(db.clone());
    user(&db, "boss", "manager").await;
    let m = t.login("boss", "boss").await;
    closed_shift(
        &db,
        f.ana,
        f.pack,
        mon(9, 6),
        mon(16, 54),
        "tap",
        true,
        false,
    )
    .await;
    closed_shift(
        &db,
        f.bo,
        f.recv,
        mon(10, 0),
        mon(18, 0),
        "auto",
        false,
        true,
    )
    .await;
    // Still open: not exported.
    p1_support::open_shift(&db, f.ana, f.pack, None, local(8, 9, 0, 0)).await;

    let req = Request::get("/api/timesheets/export.csv?from=2026-12-07&to=2026-12-13")
        .header(header::COOKIE, &m)
        .body(Body::empty())
        .unwrap();
    let res = t.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()[header::CONTENT_TYPE],
        "text/csv; charset=utf-8"
    );
    assert_eq!(
        res.headers()[header::CONTENT_DISPOSITION],
        "attachment; filename=\"timesheets_2026-12-07_2026-12-13.csv\""
    );
    let body =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    let lines: Vec<&str> = body.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(
        lines,
        vec![
            "worker_name,badge_id,date,station,clock_in,clock_out,duration,flags",
            "Ana Test,B1001,2026-12-07,Packing,2026-12-07 09:06,2026-12-07 16:54,7:48,late",
            "Bo Test,B1002,2026-12-07,Receiving,2026-12-07 10:00,2026-12-07 18:00,8:00,walk_in;auto_closed",
        ]
    );

    // Only Ana.
    let req = Request::get(format!(
        "/api/timesheets/export.csv?from=2026-12-07&to=2026-12-13&workerIds={}",
        f.ana
    ))
    .header(header::COOKIE, &m)
    .body(Body::empty())
    .unwrap();
    let res = t.app.clone().oneshot(req).await.unwrap();
    let body =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert_eq!(body.matches("\r\n").count(), 2);
}

#[sqlx::test]
async fn only_managers_export(db: PgPool) {
    fixture(&db).await;
    let t = TestApp::new(db.clone());
    user(&db, "super", "supervisor").await;
    let s = t.login("super", "super").await;
    let res = t
        .get(
            "/api/timesheets/export.csv?from=2026-12-07&to=2026-12-13",
            &s,
        )
        .await;
    assert_eq!(
        (res.status, res.code()),
        (StatusCode::FORBIDDEN, "NOT_AUTHORIZED")
    );
}
