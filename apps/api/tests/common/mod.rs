//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! Shared helpers for the API integration tests: build the app on a fresh
//! `#[sqlx::test]` database, call it in-process, create accounts and workers.

#![allow(dead_code)]

use axum::{
    body::Body,
    http::{header, HeaderMap, Method, Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::Value;
use shiftdeck_api::{
    app,
    boundary::{email_notifier::EmailNotifier, realtime::Hub},
    config::Config,
    control::auth_controller::hash_password,
    state::AppState,
};
use sqlx::PgPool;
use tower::ServiceExt;

pub struct TestApp {
    pub app: Router,
    pub db: PgPool,
    pub mailer: EmailNotifier,
}

pub struct Res {
    pub status: StatusCode,
    pub body: Value,
    pub headers: HeaderMap,
}

impl Res {
    /// The `error.code` of an error body.
    pub fn code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or("")
    }
}

impl TestApp {
    pub fn new(db: PgPool) -> Self {
        let mailer = EmailNotifier::capture();
        let state = AppState::new(db.clone(), Hub::new(), mailer.clone(), Config::for_tests());
        Self {
            app: app(state),
            db,
            mailer,
        }
    }

    pub async fn call(
        &self,
        method: Method,
        uri: &str,
        cookie: Option<&str>,
        body: Option<Value>,
    ) -> Res {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        let req = match body {
            Some(b) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or(Value::Null)
        };
        Res {
            status,
            body,
            headers,
        }
    }

    pub async fn get(&self, uri: &str, cookie: &str) -> Res {
        self.call(Method::GET, uri, Some(cookie), None).await
    }

    pub async fn post(&self, uri: &str, cookie: &str, body: Value) -> Res {
        self.call(Method::POST, uri, Some(cookie), Some(body)).await
    }

    pub async fn patch(&self, uri: &str, cookie: &str, body: Value) -> Res {
        self.call(Method::PATCH, uri, Some(cookie), Some(body))
            .await
    }

    /// Logs in and returns the `Cookie` header value for later calls.
    pub async fn login(&self, username: &str, password: &str) -> String {
        let res = self
            .call(
                Method::POST,
                "/api/auth/login",
                None,
                Some(serde_json::json!({ "username": username, "password": password })),
            )
            .await;
        assert_eq!(res.status, StatusCode::OK, "login {username}: {}", res.body);
        let set_cookie = res.headers[header::SET_COOKIE].to_str().unwrap();
        set_cookie.split(';').next().unwrap().to_string()
    }
}

/// Creates an active account whose password equals its username.
pub async fn user(db: &PgPool, username: &str, role: &str) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO users (username, password_hash, role) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(username)
    .bind(hash_password(username).unwrap())
    .bind(role)
    .fetch_one(db)
    .await
    .unwrap()
}

/// Creates an active worker record, optionally linked to an account.
pub async fn worker(
    db: &PgPool,
    first: &str,
    badge: &str,
    user_id: Option<i64>,
    cap: Option<i32>,
) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO workers (user_id, first_name, last_name, email, badge_id, weekly_hour_cap)
         VALUES ($1, $2, 'Test', $3, $4, $5) RETURNING id",
    )
    .bind(user_id)
    .bind(first)
    .bind(format!("{}@example.com", first.to_lowercase()))
    .bind(badge)
    .bind(cap)
    .fetch_one(db)
    .await
    .unwrap()
}
