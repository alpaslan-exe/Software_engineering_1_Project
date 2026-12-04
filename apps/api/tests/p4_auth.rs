//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! Integration tests for Log In (UC-01): FR-1.1–1.4, FR-1.6, FR-1.12, NFR-4.3.

mod common;

use axum::http::{header, Method, StatusCode};
use common::{user, worker, TestApp};
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test]
async fn login_starts_a_session_and_me_returns_the_linked_worker(db: PgPool) {
    let t = TestApp::new(db.clone());
    let uid = user(&db, "worker1", "worker").await;
    worker(&db, "Ana", "B1001", Some(uid), Some(32)).await;

    let res = t
        .call(
            Method::POST,
            "/api/auth/login",
            None,
            Some(json!({"username": "worker1", "password": "worker1"})),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    let cookie = res.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.starts_with("sd_session="));
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Lax"));
    assert_eq!(res.body["role"], "worker");
    assert_eq!(res.body["worker"]["firstName"], "Ana");
    assert_eq!(res.body["worker"]["hourCap"], 32);

    let cookie = cookie.split(';').next().unwrap();
    let me = t.get("/api/me", cookie).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["username"], "worker1");
    assert!(me.body["workerId"].is_number());
}

#[sqlx::test]
async fn wrong_password_unknown_user_and_disabled_account_get_the_same_error(db: PgPool) {
    let t = TestApp::new(db.clone());
    let uid = user(&db, "worker1", "worker").await;
    user(&db, "gone", "worker").await;
    sqlx::query("UPDATE users SET active = false WHERE username = 'gone'")
        .execute(&db)
        .await
        .unwrap();

    for (u, p) in [("worker1", "nope"), ("nobody", "nobody"), ("gone", "gone")] {
        let res = t
            .call(
                Method::POST,
                "/api/auth/login",
                None,
                Some(json!({"username": u, "password": p})),
            )
            .await;
        assert_eq!(res.status, StatusCode::UNAUTHORIZED, "{u}");
        assert_eq!(res.code(), "INVALID_CREDENTIALS");
        assert_eq!(res.body["error"]["message"], "Invalid username or password");
        assert!(res.headers.get(header::SET_COOKIE).is_none());
    }
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id = $1")
        .bind(uid)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(sessions, 0);
}

#[sqlx::test]
async fn missing_field_is_a_400_in_the_shared_shape(db: PgPool) {
    let t = TestApp::new(db);
    let res = t
        .call(
            Method::POST,
            "/api/auth/login",
            None,
            Some(json!({"username": "x"})),
        )
        .await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST);
    assert_eq!(res.code(), "BAD_REQUEST");
}

#[sqlx::test]
async fn no_cookie_is_unauthenticated(db: PgPool) {
    let t = TestApp::new(db);
    let res = t.call(Method::GET, "/api/me", None, None).await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    assert_eq!(res.code(), "UNAUTHENTICATED");
}

#[sqlx::test]
async fn session_expires_after_30_idle_minutes(db: PgPool) {
    let t = TestApp::new(db.clone());
    user(&db, "super", "supervisor").await;
    let cookie = t.login("super", "super").await;

    // 29 idle minutes: still valid, and the call refreshes last_seen_at.
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '29 minutes'")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(t.get("/api/me", &cookie).await.status, StatusCode::OK);

    // 31 idle minutes: expired, and the session row is gone.
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '31 minutes'")
        .execute(&db)
        .await
        .unwrap();
    let res = t.get("/api/me", &cookie).await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    assert_eq!(res.code(), "SESSION_EXPIRED");
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test]
async fn logout_ends_the_session(db: PgPool) {
    let t = TestApp::new(db.clone());
    user(&db, "manager", "manager").await;
    let cookie = t.login("manager", "manager").await;
    let res = t
        .call(Method::POST, "/api/auth/logout", Some(&cookie), None)
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert!(res.headers[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .contains("sd_session="));
    assert_eq!(t.get("/api/me", &cookie).await.code(), "UNAUTHENTICATED");
}

#[sqlx::test]
async fn unlinked_account_has_null_worker(db: PgPool) {
    let t = TestApp::new(db.clone());
    user(&db, "worker9", "worker").await;
    let cookie = t.login("worker9", "worker9").await;
    let me = t.get("/api/me", &cookie).await;
    assert!(me.body["workerId"].is_null());
    assert!(me.body["worker"].is_null());
    // Worker endpoints refuse an unlinked account with the FR-1.12 text.
    let res = t.get("/api/time-off", &cookie).await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
    assert_eq!(res.code(), "NOT_LINKED");
    assert_eq!(
        res.body["error"]["message"],
        "Your account is not linked to a worker record yet. Ask your manager."
    );
}

#[sqlx::test]
async fn a_wrong_role_gets_not_authorized(db: PgPool) {
    let t = TestApp::new(db.clone());
    user(&db, "worker1", "worker").await;
    let cookie = t.login("worker1", "worker1").await;
    let res = t.get("/api/accounts", &cookie).await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
    assert_eq!(res.code(), "NOT_AUTHORIZED");
    assert_eq!(res.body["error"]["message"], "Not authorized");
}
