//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! Login sessions (table `sessions`). Only the SHA-256 of the cookie token is
//! stored, so a database leak does not leak live sessions.

use chrono::{DateTime, Duration, Utc};
use sqlx::PgExecutor;

/// A session joined with its account and the linked worker record, if any.
#[derive(Clone, Debug, sqlx::FromRow)]
pub struct SessionRow {
    pub user_id: i64,
    pub username: String,
    pub role: String,
    pub active: bool,
    pub worker_id: Option<i64>,
    pub last_seen_at: DateTime<Utc>,
}

pub async fn insert<'e>(
    ex: impl PgExecutor<'e>,
    token_hash: &str,
    user_id: i64,
    now: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, created_at, last_seen_at) VALUES ($1, $2, $3, $3)",
    )
    .bind(token_hash)
    .bind(user_id)
    .bind(now)
    .execute(ex)
    .await
    .map(|_| ())
}

pub async fn find<'e>(
    ex: impl PgExecutor<'e>,
    token_hash: &str,
) -> Result<Option<SessionRow>, sqlx::Error> {
    sqlx::query_as::<_, SessionRow>(
        "SELECT s.user_id, u.username, u.role, u.active, w.id AS worker_id, s.last_seen_at
           FROM sessions s
           JOIN users u ON u.id = s.user_id
           LEFT JOIN workers w ON w.user_id = u.id
          WHERE s.token_hash = $1",
    )
    .bind(token_hash)
    .fetch_optional(ex)
    .await
}

pub async fn touch<'e>(
    ex: impl PgExecutor<'e>,
    token_hash: &str,
    now: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sessions SET last_seen_at = $2 WHERE token_hash = $1")
        .bind(token_hash)
        .bind(now)
        .execute(ex)
        .await
        .map(|_| ())
}

pub async fn delete<'e>(ex: impl PgExecutor<'e>, token_hash: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
        .bind(token_hash)
        .execute(ex)
        .await
        .map(|_| ())
}

/// Ends every session of one account (used when an account is disabled).
pub async fn delete_for_user<'e>(ex: impl PgExecutor<'e>, user_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(ex)
        .await
        .map(|_| ())
}

/// Removes sessions idle for longer than `idle`.
pub async fn delete_idle<'e>(
    ex: impl PgExecutor<'e>,
    now: DateTime<Utc>,
    idle: Duration,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sessions WHERE last_seen_at < $1")
        .bind(now - idle)
        .execute(ex)
        .await
        .map(|_| ())
}
