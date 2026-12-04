//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! Integration tests for Request Time Off (UC-11) and Decide Time-Off Request
//! (UC-12): FR-3.4, 3.4.1, 3.5, 3.5.1, 3.8.

mod common;

use axum::http::StatusCode;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::America::Detroit;
use common::{user, worker, TestApp};
use serde_json::json;
use sqlx::PgPool;

struct World {
    t: TestApp,
    worker: String,
    other: String,
    supervisor: String,
    worker_id: i64,
    other_id: i64,
}

async fn world(db: PgPool) -> World {
    let t = TestApp::new(db.clone());
    let u1 = user(&db, "worker1", "worker").await;
    let u2 = user(&db, "worker2", "worker").await;
    user(&db, "super", "supervisor").await;
    let worker_id = worker(&db, "Ana", "B1001", Some(u1), Some(40)).await;
    let other_id = worker(&db, "Bo", "B1002", Some(u2), Some(40)).await;
    World {
        worker: t.login("worker1", "worker1").await,
        other: t.login("worker2", "worker2").await,
        supervisor: t.login("super", "super").await,
        t,
        worker_id,
        other_id,
    }
}

fn d(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

#[sqlx::test]
async fn end_before_start_is_rejected(db: PgPool) {
    let w = world(db).await;
    let res =
        w.t.post(
            "/api/time-off",
            &w.worker,
            json!({"startDate": "2027-01-10", "endDate": "2027-01-09", "reason": "x"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(res.code(), "END_BEFORE_START");
    // Boundary: a one-day request (end = start) is valid.
    let res =
        w.t.post(
            "/api/time-off",
            &w.worker,
            json!({"startDate": "2027-01-10", "endDate": "2027-01-10"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED);
    assert_eq!(res.body["state"], "pending");
    assert_eq!(res.body["reason"], "");
}

#[sqlx::test]
async fn worker_submits_and_sees_own_requests_supervisor_sees_the_queue(db: PgPool) {
    let w = world(db).await;
    let res =
        w.t.post(
            "/api/time-off",
            &w.worker,
            json!({"startDate": "2027-01-10", "endDate": "2027-01-12", "reason": "Family trip"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED);
    assert_eq!(res.body["workerId"], w.worker_id);
    assert_eq!(res.body["workerName"], "Ana Test");
    assert_eq!(res.body["startDate"], "2027-01-10");
    w.t.post(
        "/api/time-off",
        &w.other,
        json!({"startDate": "2027-02-01", "endDate": "2027-02-01"}),
    )
    .await;

    let mine = w.t.get("/api/time-off", &w.worker).await;
    assert_eq!(mine.body.as_array().unwrap().len(), 1);
    let queue = w.t.get("/api/time-off?state=pending", &w.supervisor).await;
    assert_eq!(queue.body.as_array().unwrap().len(), 2);

    // Managers have no time-off screen; a worker cannot submit for a supervisor.
    user(&w.t.db, "manager", "manager").await;
    let m = w.t.login("manager", "manager").await;
    assert_eq!(w.t.get("/api/time-off", &m).await.code(), "NOT_AUTHORIZED");
    let res =
        w.t.post(
            "/api/time-off",
            &w.supervisor,
            json!({"startDate": "2027-01-10", "endDate": "2027-01-10"}),
        )
        .await;
    assert_eq!(res.code(), "NOT_AUTHORIZED");
}

#[sqlx::test]
async fn worker_cancels_only_their_own_pending_request(db: PgPool) {
    let w = world(db).await;
    let id =
        w.t.post(
            "/api/time-off",
            &w.worker,
            json!({"startDate": "2027-01-10", "endDate": "2027-01-10"}),
        )
        .await
        .body["id"]
            .as_i64()
            .unwrap();
    let url = format!("/api/time-off/{id}");

    let res = w.t.patch(&url, &w.other, json!({"action": "cancel"})).await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);

    let res =
        w.t.patch(&url, &w.worker, json!({"action": "cancel"}))
            .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.body["request"]["state"], "canceled");

    let again =
        w.t.patch(&url, &w.worker, json!({"action": "cancel"}))
            .await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.code(), "STATE_CONFLICT");
    let approve =
        w.t.patch(&url, &w.supervisor, json!({"action": "approve"}))
            .await;
    assert_eq!(approve.code(), "STATE_CONFLICT");
}

#[sqlx::test]
async fn only_a_supervisor_decides_and_unknown_actions_are_rejected(db: PgPool) {
    let w = world(db).await;
    let id =
        w.t.post(
            "/api/time-off",
            &w.worker,
            json!({"startDate": "2027-01-10", "endDate": "2027-01-10"}),
        )
        .await
        .body["id"]
            .as_i64()
            .unwrap();
    let url = format!("/api/time-off/{id}");
    assert_eq!(
        w.t.patch(&url, &w.worker, json!({"action": "approve"}))
            .await
            .code(),
        "NOT_AUTHORIZED"
    );
    assert_eq!(
        w.t.patch(&url, &w.supervisor, json!({"action": "cancel"}))
            .await
            .code(),
        "NOT_AUTHORIZED"
    );
    assert_eq!(
        w.t.patch(&url, &w.supervisor, json!({"action": "maybe"}))
            .await
            .code(),
        "BAD_REQUEST"
    );
    assert_eq!(
        w.t.patch(
            "/api/time-off/9999",
            &w.supervisor,
            json!({"action": "deny"})
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test]
async fn deny_leaves_the_schedule_and_emails_the_worker(db: PgPool) {
    let w = world(db).await;
    let id =
        w.t.post(
            "/api/time-off",
            &w.worker,
            json!({"startDate": "2027-01-10", "endDate": "2027-01-11"}),
        )
        .await
        .body["id"]
            .as_i64()
            .unwrap();
    let res =
        w.t.patch(
            &format!("/api/time-off/{id}"),
            &w.supervisor,
            json!({"action": "deny"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.body["request"]["state"], "denied");
    assert_eq!(res.body["reopenedShiftIds"], json!([]));
    let sent = w.t.mailer.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, "ana@example.com");
    assert!(sent[0].subject.starts_with("Time off denied"));
}

/// Inserts a scheduled shift at local `date` 09:00–17:00 Detroit time.
async fn shift(db: &PgPool, run: i64, station: i64, worker: i64, date: NaiveDate) -> i64 {
    let at = |h| {
        Detroit
            .from_local_datetime(&date.and_time(NaiveTime::from_hms_opt(h, 0, 0).unwrap()))
            .single()
            .unwrap()
            .with_timezone(&Utc)
    };
    sqlx::query_scalar(
        "INSERT INTO scheduled_shifts (run_id, station_id, worker_id, starts_at, ends_at)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(run)
    .bind(station)
    .bind(worker)
    .bind(at(9))
    .bind(at(17))
    .fetch_one(db)
    .await
    .unwrap()
}

async fn run(db: &PgPool, template: i64, week_start: NaiveDate, state: &str) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO schedule_runs (template_id, week_start, state, inputs_hash) VALUES ($1, $2, $3, 'test') RETURNING id",
    )
    .bind(template)
    .bind(week_start)
    .bind(state)
    .fetch_one(db)
    .await
    .unwrap()
}

#[sqlx::test]
async fn approve_reopens_only_future_published_shifts_inside_the_range(db: PgPool) {
    let w = world(db.clone()).await;
    let station: i64 = sqlx::query_scalar(
        "INSERT INTO stations (code, name) VALUES ('PACK', 'Packing') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let template: i64 = sqlx::query_scalar(
        "INSERT INTO demand_templates (name, effective_from, effective_to) VALUES ('T', '2020-01-01', '2099-12-31') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .unwrap();

    let today = Utc::now().with_timezone(&Detroit).date_naive();
    let yesterday = today - Duration::days(1);
    let this_monday = yesterday - Duration::days(yesterday.weekday().num_days_from_monday() as i64);
    let future_monday = this_monday + Duration::days(14);

    let past_run = run(&db, template, this_monday, "published").await;
    let pub_run = run(&db, template, future_monday, "published").await;
    let draft_run = run(&db, template, future_monday, "draft").await;

    let past = shift(&db, past_run, station, w.worker_id, yesterday).await;
    let tue = shift(
        &db,
        pub_run,
        station,
        w.worker_id,
        future_monday + Duration::days(1),
    )
    .await;
    let wed = shift(
        &db,
        pub_run,
        station,
        w.worker_id,
        future_monday + Duration::days(2),
    )
    .await;
    let fri = shift(
        &db,
        pub_run,
        station,
        w.worker_id,
        future_monday + Duration::days(4),
    )
    .await;
    let draft = shift(
        &db,
        draft_run,
        station,
        w.worker_id,
        future_monday + Duration::days(1),
    )
    .await;
    let coworker = shift(
        &db,
        pub_run,
        station,
        w.other_id,
        future_monday + Duration::days(1),
    )
    .await;

    let res = w
        .t
        .post(
            "/api/time-off",
            &w.worker,
            json!({"startDate": d(yesterday), "endDate": d(future_monday + Duration::days(2)), "reason": "Surgery"}),
        )
        .await;
    let id = res.body["id"].as_i64().unwrap();

    let res =
        w.t.patch(
            &format!("/api/time-off/{id}"),
            &w.supervisor,
            json!({"action": "approve"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["request"]["state"], "approved");
    assert_eq!(res.body["reopenedShiftIds"], json!([tue, wed]));

    let state = |id: i64| {
        let db = db.clone();
        async move {
            sqlx::query_as::<_, (String, Option<i64>)>(
                "SELECT state, worker_id FROM scheduled_shifts WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&db)
            .await
            .unwrap()
        }
    };
    assert_eq!(state(tue).await, ("open".into(), None));
    assert_eq!(state(wed).await, ("open".into(), None));
    assert_eq!(
        state(past).await,
        ("scheduled".into(), Some(w.worker_id)),
        "already started"
    );
    assert_eq!(
        state(fri).await,
        ("scheduled".into(), Some(w.worker_id)),
        "outside the range"
    );
    assert_eq!(
        state(draft).await,
        ("scheduled".into(), Some(w.worker_id)),
        "draft run"
    );
    assert_eq!(
        state(coworker).await,
        ("scheduled".into(), Some(w.other_id)),
        "someone else's"
    );

    let decided: (Option<i64>, bool) = sqlx::query_as(
        "SELECT decided_by, decided_at IS NOT NULL FROM time_off_requests WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(decided.0.is_some() && decided.1);

    let sent = w.t.mailer.sent();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].subject.starts_with("Time off approved"));
    assert!(
        sent[0].body.contains("2 scheduled shifts"),
        "{}",
        sent[0].body
    );

    // Approving twice is a state conflict and changes nothing.
    let again =
        w.t.patch(
            &format!("/api/time-off/{id}"),
            &w.supervisor,
            json!({"action": "approve"}),
        )
        .await;
    assert_eq!(again.code(), "STATE_CONFLICT");
    assert_eq!(w.t.mailer.sent().len(), 1);
}
