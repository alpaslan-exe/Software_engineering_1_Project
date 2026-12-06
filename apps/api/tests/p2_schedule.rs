//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! Integration tests for Generate (UC-17), Adjust (UC-18) and Publish (UC-19)
//! Schedule, the stations list and the template endpoints, through the real
//! HTTP router.
//!
//! Fixture: stations PACK and RECV; a "Standard week" template with Monday
//! PACK 09:00–13:00 × 2 and RECV 13:00–17:00 × 1; workers Ana (cap 40,
//! preferred Monday 08:00–18:00) and Bo (cap 4, available Monday 08:00–18:00);
//! week 2026-12-07 (Monday), America/Detroit.

mod common;

use axum::http::StatusCode;
use common::{user, worker, TestApp};
use serde_json::{json, Value};
use sqlx::PgPool;

const WEEK: &str = "2026-12-07";

struct Fx {
    t: TestApp,
    m: String,
    template: i64,
    ana: i64,
    bo: i64,
}

async fn fixture(db: &PgPool) -> Fx {
    let t = TestApp::new(db.clone());
    user(db, "boss", "manager").await;
    let m = t.login("boss", "boss").await;
    let pack: i64 = sqlx::query_scalar(
        "INSERT INTO stations (code, name, zone) VALUES ('PACK', 'Packing', 'A') RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();
    let recv: i64 = sqlx::query_scalar(
        "INSERT INTO stations (code, name, zone) VALUES ('RECV', 'Receiving', 'B') RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();
    let template: i64 = sqlx::query_scalar(
        "INSERT INTO demand_templates (name, effective_from, effective_to)
         VALUES ('Standard week', '2026-01-01', '2026-12-31') RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();
    for (station, start, end, head) in [(pack, "09:00", "13:00", 2), (recv, "13:00", "17:00", 1)] {
        sqlx::query(
            "INSERT INTO demand_slots (template_id, station_id, weekday, start_time, end_time, head_count)
             VALUES ($1, $2, 1, $3::time, $4::time, $5)",
        )
        .bind(template)
        .bind(station)
        .bind(start)
        .bind(end)
        .bind(head)
        .execute(db)
        .await
        .unwrap();
    }
    let ana = worker(db, "Ana", "B1001", None, Some(40)).await;
    let bo = worker(db, "Bo", "B1002", None, Some(4)).await;
    availability(db, ana, "preferred").await;
    availability(db, bo, "available").await;
    Fx {
        t,
        m,
        template,
        ana,
        bo,
    }
}

async fn availability(db: &PgPool, worker_id: i64, pref: &str) {
    sqlx::query(
        "INSERT INTO availability (worker_id, weekday, start_time, end_time, preference)
         VALUES ($1, 1, '08:00', '18:00', $2)",
    )
    .bind(worker_id)
    .bind(pref)
    .execute(db)
    .await
    .unwrap();
}

async fn generate(f: &Fx, week: &str) -> common::Res {
    f.t.post(
        "/api/schedule/runs",
        &f.m,
        json!({"templateId": f.template, "weekStart": week}),
    )
    .await
}

fn shifts_of(body: &Value, worker: Option<i64>) -> Vec<Value> {
    body["shifts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["workerId"].as_i64() == worker)
        .cloned()
        .collect()
}

#[sqlx::test]
async fn manager_generates_a_draft_with_coverage(db: PgPool) {
    let f = fixture(&db).await;
    let res = generate(&f, WEEK).await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    let run = &res.body["run"];
    assert_eq!(run["state"], "draft");
    assert_eq!(run["weekStart"], WEEK);
    // 09:00 PACK × 2: Ana (preferred) and Bo; 13:00 RECV: Ana (Bo is at his 4 h cap).
    assert_eq!(shifts_of(&res.body, Some(f.ana)).len(), 2);
    assert_eq!(shifts_of(&res.body, Some(f.bo)).len(), 1);
    assert_eq!(run["unfilledCount"], 0);
    assert_eq!(run["coveragePct"], 100.0);
    let pack = shifts_of(&res.body, Some(f.bo));
    assert_eq!(pack[0]["startsAt"], "2026-12-07T14:00:00Z");
    let workers = res.body["workers"].as_array().unwrap();
    let ana = workers.iter().find(|w| w["id"] == f.ana).unwrap();
    assert_eq!(
        (ana["scheduledMinutes"].as_i64(), ana["hourCap"].as_i64()),
        (Some(480), Some(40))
    );

    let list =
        f.t.get(&format!("/api/schedule/runs?weekStart={WEEK}"), &f.m)
            .await;
    assert_eq!(list.body.as_array().unwrap().len(), 1);
}

#[sqlx::test]
async fn regenerating_replaces_the_draft(db: PgPool) {
    let f = fixture(&db).await;
    let first = generate(&f, WEEK).await.body["run"]["id"].as_i64().unwrap();
    let second = generate(&f, WEEK).await;
    assert_eq!(second.status, StatusCode::CREATED);
    assert_ne!(second.body["run"]["id"].as_i64().unwrap(), first);
    let gone = f.t.get(&format!("/api/schedule/runs/{first}"), &f.m).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn unfilled_units_become_open_rows(db: PgPool) {
    let f = fixture(&db).await;
    sqlx::query("UPDATE workers SET active = false WHERE id = $1")
        .bind(f.ana)
        .execute(&db)
        .await
        .unwrap();
    let res = generate(&f, WEEK).await;
    let open = shifts_of(&res.body, None);
    assert_eq!(open.len(), 2);
    assert!(open.iter().all(|s| s["state"] == "open"));
    assert_eq!(res.body["run"]["unfilledCount"], 2);
    assert_eq!(res.body["run"]["coveragePct"], 33.3);
}

#[sqlx::test]
async fn generate_validates_week_and_inputs(db: PgPool) {
    let f = fixture(&db).await;
    let tuesday = generate(&f, "2026-12-08").await;
    assert_eq!(
        (tuesday.status, tuesday.code()),
        (StatusCode::UNPROCESSABLE_ENTITY, "INVALID_WEEK")
    );
    let outside = generate(&f, "2027-01-04").await;
    assert_eq!(outside.code(), "INVALID_WEEK");

    let carl = worker(&db, "Carl", "B1003", None, None).await;
    let res = generate(&f, WEEK).await;
    assert_eq!(
        (res.status, res.code()),
        (StatusCode::UNPROCESSABLE_ENTITY, "MISSING_INPUTS")
    );
    assert_eq!(
        res.body["error"]["details"]["missing"],
        json!([{"workerId": carl, "name": "Carl Test", "missing": ["availability", "hourCap"]}])
    );
}

#[sqlx::test]
async fn manager_drags_shifts_with_overlap_and_cap_checks(db: PgPool) {
    let f = fixture(&db).await;
    let res = generate(&f, WEEK).await;
    let run = res.body["run"]["id"].as_i64().unwrap();
    let bo_shift = shifts_of(&res.body, Some(f.bo))[0]["id"].as_i64().unwrap();
    let ana_recv = shifts_of(&res.body, Some(f.ana))
        .into_iter()
        .find(|s| s["startsAt"] == "2026-12-07T18:00:00Z")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let uri = |shift: i64| format!("/api/schedule/runs/{run}/shifts/{shift}");

    // Bo's 09:00 shift onto Ana: she already works 09:00–13:00.
    let overlap =
        f.t.patch(&uri(bo_shift), &f.m, json!({"workerId": f.ana}))
            .await;
    assert_eq!(
        (overlap.status, overlap.code()),
        (StatusCode::CONFLICT, "OVERLAP")
    );
    // Ana's 13:00 shift onto Bo: 4 h + 4 h is over his 4 h cap.
    let cap =
        f.t.patch(&uri(ana_recv), &f.m, json!({"workerId": f.bo}))
            .await;
    assert_eq!(
        (cap.status, cap.code()),
        (StatusCode::CONFLICT, "OVER_HOUR_CAP")
    );
    assert_eq!(cap.body["error"]["details"]["capHours"], 4);

    // Drag Bo's shift to Unfilled, then onto nobody else: coverage drops.
    let unfilled =
        f.t.patch(&uri(bo_shift), &f.m, json!({"workerId": null}))
            .await;
    assert_eq!(unfilled.status, StatusCode::OK, "{}", unfilled.body);
    assert_eq!(unfilled.body["run"]["unfilledCount"], 1);
    assert_eq!(unfilled.body["run"]["coveragePct"], 66.7);
    assert_eq!(shifts_of(&unfilled.body, None)[0]["state"], "open");
    // And back onto Bo.
    let back =
        f.t.patch(&uri(bo_shift), &f.m, json!({"workerId": f.bo}))
            .await;
    assert_eq!(back.body["run"]["coveragePct"], 100.0);
}

#[sqlx::test]
async fn publish_locks_the_run_and_blocks_the_week(db: PgPool) {
    let f = fixture(&db).await;
    let res = generate(&f, WEEK).await;
    let run = res.body["run"]["id"].as_i64().unwrap();
    let shift = res.body["shifts"][0]["id"].as_i64().unwrap();

    let published =
        f.t.post(
            &format!("/api/schedule/runs/{run}/publish"),
            &f.m,
            json!({}),
        )
        .await;
    assert_eq!(published.status, StatusCode::OK, "{}", published.body);
    assert_eq!(published.body["run"]["state"], "published");

    let again =
        f.t.post(
            &format!("/api/schedule/runs/{run}/publish"),
            &f.m,
            json!({}),
        )
        .await;
    assert_eq!(
        (again.status, again.code()),
        (StatusCode::CONFLICT, "RUN_LOCKED")
    );
    let drag =
        f.t.patch(
            &format!("/api/schedule/runs/{run}/shifts/{shift}"),
            &f.m,
            json!({"workerId": null}),
        )
        .await;
    assert_eq!(drag.code(), "RUN_LOCKED");
    let regen = generate(&f, WEEK).await;
    assert_eq!(
        (regen.status, regen.code()),
        (StatusCode::CONFLICT, "WEEK_ALREADY_PUBLISHED")
    );
}

#[sqlx::test]
async fn scheduling_is_manager_only_and_stations_are_for_everyone(db: PgPool) {
    let f = fixture(&db).await;
    user(&db, "super", "supervisor").await;
    let s = f.t.login("super", "super").await;
    let res =
        f.t.post(
            "/api/schedule/runs",
            &s,
            json!({"templateId": f.template, "weekStart": WEEK}),
        )
        .await;
    assert_eq!(
        (res.status, res.code()),
        (StatusCode::FORBIDDEN, "NOT_AUTHORIZED")
    );

    let stations = f.t.get("/api/stations", &s).await;
    assert_eq!(stations.status, StatusCode::OK);
    assert_eq!(
        stations.body,
        json!([
            {"id": stations.body[0]["id"], "code": "PACK", "name": "Packing", "zone": "A"},
            {"id": stations.body[1]["id"], "code": "RECV", "name": "Receiving", "zone": "B"}
        ])
    );
}

#[sqlx::test]
async fn templates_are_listed_with_their_slots(db: PgPool) {
    let f = fixture(&db).await;
    let list = f.t.get("/api/demand-templates", &f.m).await;
    assert_eq!(list.body[0]["name"], "Standard week");
    assert_eq!(list.body[0]["slotCount"], 2);
    let detail =
        f.t.get(&format!("/api/demand-templates/{}", f.template), &f.m)
            .await;
    assert_eq!(detail.body["effectiveFrom"], "2026-01-01");
    assert_eq!(detail.body["slots"][0]["startTime"], "09:00");
    assert_eq!(detail.body["slots"][0]["headCount"], 2);
    let missing = f.t.get("/api/demand-templates/999999", &f.m).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}
