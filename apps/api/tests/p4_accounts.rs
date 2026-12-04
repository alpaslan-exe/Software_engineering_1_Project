//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! Integration tests for Manage User Accounts (UC-22) and Set Hour Caps
//! (UC-23): FR-1.5–1.7, FR-1.9, 1.9.1, 1.10, FR-5.2.

mod common;

use axum::http::StatusCode;
use common::{user, worker, TestApp};
use serde_json::json;
use sqlx::PgPool;

async fn manager(t: &TestApp) -> String {
    user(&t.db, "manager", "manager").await;
    t.login("manager", "manager").await
}

#[sqlx::test]
async fn manager_creates_an_account_that_can_log_in(db: PgPool) {
    let t = TestApp::new(db);
    let m = manager(&t).await;
    let res = t
        .post(
            "/api/accounts",
            &m,
            json!({"username": "ana", "password": "pass1234", "role": "worker"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    assert_eq!(res.body["username"], "ana");
    assert_eq!(res.body["role"], "worker");
    assert_eq!(res.body["active"], true);
    assert!(res.body["workerId"].is_null());
    t.login("ana", "pass1234").await;

    let list = t.get("/api/accounts", &m).await;
    assert_eq!(list.body.as_array().unwrap().len(), 2);
}

#[sqlx::test]
async fn create_account_rejects_taken_username_bad_role_and_short_password(db: PgPool) {
    let t = TestApp::new(db);
    let m = manager(&t).await;
    let taken = t
        .post(
            "/api/accounts",
            &m,
            json!({"username": "manager", "password": "pass1234", "role": "worker"}),
        )
        .await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert_eq!(taken.code(), "USERNAME_TAKEN");

    let role = t
        .post(
            "/api/accounts",
            &m,
            json!({"username": "bo", "password": "pass1234", "role": "admin"}),
        )
        .await;
    assert_eq!(role.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(role.code(), "VALIDATION");

    let short = t
        .post(
            "/api/accounts",
            &m,
            json!({"username": "bo", "password": "abc", "role": "worker"}),
        )
        .await;
    assert_eq!(short.code(), "VALIDATION");
}

#[sqlx::test]
async fn supervisor_cannot_manage_accounts(db: PgPool) {
    let t = TestApp::new(db.clone());
    user(&db, "super", "supervisor").await;
    let s = t.login("super", "super").await;
    let res = t
        .post(
            "/api/accounts",
            &s,
            json!({"username": "x1", "password": "pass1234", "role": "worker"}),
        )
        .await;
    assert_eq!(res.code(), "NOT_AUTHORIZED");
    // Supervisors may read worker records (GET /api/workers is S, M).
    assert_eq!(t.get("/api/workers", &s).await.status, StatusCode::OK);
}

#[sqlx::test]
async fn disabling_an_account_blocks_login_and_ends_its_sessions(db: PgPool) {
    let t = TestApp::new(db.clone());
    let m = manager(&t).await;
    let wid = user(&db, "worker1", "worker").await;
    let w = t.login("worker1", "worker1").await;

    let res = t
        .patch(
            &format!("/api/accounts/{wid}"),
            &m,
            json!({"active": false}),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.body["active"], false);
    assert_eq!(t.get("/api/me", &w).await.code(), "UNAUTHENTICATED");
    let login = t
        .call(
            axum::http::Method::POST,
            "/api/auth/login",
            None,
            Some(json!({"username": "worker1", "password": "worker1"})),
        )
        .await;
    assert_eq!(login.code(), "INVALID_CREDENTIALS");

    // Re-enabling restores log-in.
    t.patch(&format!("/api/accounts/{wid}"), &m, json!({"active": true}))
        .await;
    t.login("worker1", "worker1").await;
}

#[sqlx::test]
async fn manager_cannot_disable_their_own_account(db: PgPool) {
    let t = TestApp::new(db.clone());
    let m = manager(&t).await;
    let me = t.get("/api/me", &m).await.body["id"].as_i64().unwrap();
    let res = t
        .patch(&format!("/api/accounts/{me}"), &m, json!({"active": false}))
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(t.get("/api/me", &m).await.status, StatusCode::OK);
}

#[sqlx::test]
async fn link_is_one_to_one_and_null_unlinks(db: PgPool) {
    let t = TestApp::new(db.clone());
    let m = manager(&t).await;
    let a = user(&db, "ana", "worker").await;
    let b = user(&db, "bo", "supervisor").await;
    let w1 = worker(&db, "Ana", "B1001", None, Some(32)).await;
    let w2 = worker(&db, "Bo", "B1002", None, Some(32)).await;

    let res = t
        .patch(&format!("/api/accounts/{a}"), &m, json!({"workerId": w1}))
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.body["workerId"], w1);

    // Another account cannot take a linked worker record.
    let res = t
        .patch(&format!("/api/accounts/{b}"), &m, json!({"workerId": w1}))
        .await;
    assert_eq!(res.status, StatusCode::CONFLICT);
    assert_eq!(res.code(), "WORKER_ALREADY_LINKED");

    // Relinking an account moves its link: w1 is free again.
    let res = t
        .patch(&format!("/api/accounts/{a}"), &m, json!({"workerId": w2}))
        .await;
    assert_eq!(res.body["workerId"], w2);
    let res = t
        .patch(&format!("/api/accounts/{b}"), &m, json!({"workerId": w1}))
        .await;
    assert_eq!(
        res.body["workerId"], w1,
        "an account of any role can be linked"
    );

    // workerId: null unlinks; an absent workerId leaves the link alone.
    let res = t
        .patch(&format!("/api/accounts/{a}"), &m, json!({"active": true}))
        .await;
    assert_eq!(res.body["workerId"], w2);
    let res = t
        .patch(&format!("/api/accounts/{a}"), &m, json!({"workerId": null}))
        .await;
    assert!(res.body["workerId"].is_null());

    let unknown = t
        .patch(&format!("/api/accounts/{a}"), &m, json!({"workerId": 9999}))
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn manager_adds_and_edits_worker_records(db: PgPool) {
    let t = TestApp::new(db.clone());
    let m = manager(&t).await;
    let body = json!({"firstName": "Ana", "lastName": "Lopez", "email": "ana@example.com", "badgeId": "B1001", "hourCap": 32});
    let res = t.post("/api/workers", &m, body.clone()).await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    assert_eq!(res.body["active"], true, "a new worker record is active");
    assert_eq!(res.body["hourCap"], 32);
    let id = res.body["id"].as_i64().unwrap();

    // FR-1.9.1: a badge that belongs to another worker record is rejected.
    let dup = t.post("/api/workers", &m, body).await;
    assert_eq!(dup.status, StatusCode::CONFLICT);
    assert_eq!(dup.code(), "BADGE_TAKEN");
    let other = worker(&db, "Bo", "B1002", None, None).await;
    let dup = t
        .patch(
            &format!("/api/workers/{other}"),
            &m,
            json!({"badgeId": "B1001"}),
        )
        .await;
    assert_eq!(dup.code(), "BADGE_TAKEN");
    // Keeping your own badge is fine.
    let same = t
        .patch(
            &format!("/api/workers/{id}"),
            &m,
            json!({"badgeId": "B1001", "lastName": "Diaz"}),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK);
    assert_eq!(same.body["lastName"], "Diaz");

    // FR-1.10: inactive, and the filter on the list.
    let res = t
        .patch(&format!("/api/workers/{id}"), &m, json!({"active": false}))
        .await;
    assert_eq!(res.body["active"], false);
    let active = t.get("/api/workers?active=true", &m).await;
    assert_eq!(active.body.as_array().unwrap().len(), 1);
    let all = t.get("/api/workers", &m).await;
    assert_eq!(all.body.as_array().unwrap().len(), 2);
}

#[sqlx::test]
async fn hour_cap_must_be_between_1_and_80(db: PgPool) {
    let t = TestApp::new(db.clone());
    let m = manager(&t).await;
    let id = worker(&db, "Ana", "B1001", None, Some(32)).await;
    let url = format!("/api/workers/{id}");
    for bad in [0, -1, 81] {
        let res = t.patch(&url, &m, json!({"hourCap": bad})).await;
        assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY, "cap {bad}");
        assert_eq!(res.code(), "VALIDATION");
    }
    for good in [1, 40, 80] {
        let res = t.patch(&url, &m, json!({"hourCap": good})).await;
        assert_eq!(res.body["hourCap"], good);
    }
    // null clears the cap (FR-5.3.1 then lists it as missing).
    let res = t.patch(&url, &m, json!({"hourCap": null})).await;
    assert!(res.body["hourCap"].is_null());
}

#[sqlx::test]
async fn create_worker_validates_fields(db: PgPool) {
    let t = TestApp::new(db);
    let m = manager(&t).await;
    let res = t
        .post(
            "/api/workers",
            &m,
            json!({"firstName": " ", "lastName": "L", "email": "a@b.co", "badgeId": "B1"}),
        )
        .await;
    assert_eq!(res.code(), "VALIDATION");
    let res = t
        .post(
            "/api/workers",
            &m,
            json!({"firstName": "A", "lastName": "L", "email": "nope", "badgeId": "B1"}),
        )
        .await;
    assert_eq!(res.code(), "VALIDATION");
}
