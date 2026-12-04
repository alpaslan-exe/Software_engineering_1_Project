//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! `AuthController` «control»: Log In (UC-01). Checks credentials, starts and
//! ends sessions, and resolves the current user on every request with the
//! 30-minute idle timeout (NFR-4.3).

use std::sync::OnceLock;

use argon2::{
    password_hash::{rand_core::OsRng, rand_core::RngCore, SaltString},
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
};
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::{
    entity::{
        employee::{Employee, Role},
        session,
    },
    error::{AppError, AppResult},
};

/// FR-1.1.2 wording, also used for disabled accounts.
pub const INVALID_CREDENTIALS: &str = "Invalid username or password";

/// The authenticated caller of a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurrentUser {
    pub user_id: i64,
    pub username: String,
    pub role: Role,
    /// The linked worker record, if any (FR-1.7).
    pub worker_id: Option<i64>,
}

impl CurrentUser {
    /// FR-1.4: allows the call only for the listed roles; otherwise
    /// 403 NOT_AUTHORIZED ("Not authorized").
    pub fn require(&self, roles: &[Role]) -> AppResult<()> {
        if roles.contains(&self.role) {
            Ok(())
        } else {
            Err(AppError::not_authorized())
        }
    }
}

/// The `GET /api/me` view (also returned by log-in).
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MeView {
    pub id: i64,
    pub username: String,
    pub role: Role,
    pub worker_id: Option<i64>,
    pub worker: Option<MeWorker>,
}

/// The linked worker's name and hour cap, or `null` when not linked (FR-1.12).
#[derive(Clone, Debug, Serialize, PartialEq, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct MeWorker {
    pub first_name: String,
    pub last_name: String,
    pub hour_cap: Option<i32>,
}

/// Stateless controller; every method takes its inputs (including `now`).
pub struct AuthController;

impl AuthController {
    /// UC-01 step 4–5: checks the username and password against the active
    /// accounts and starts a session. Returns the raw cookie token and the user.
    ///
    /// A wrong username, a wrong password and a disabled account all return
    /// 401 INVALID_CREDENTIALS with the same text (FR-1.1.2, FR-1.6).
    pub async fn login(
        db: &PgPool,
        username: &str,
        password: &str,
        now: DateTime<Utc>,
        idle_minutes: i64,
    ) -> AppResult<(String, Employee)> {
        let employee = Employee::find_by_username(db, username.trim()).await?;
        // Verify against a dummy hash when the user does not exist, so the
        // response time does not reveal which usernames exist.
        let hash = employee
            .as_ref()
            .map(|e| e.password_hash.as_str())
            .unwrap_or_else(|| dummy_hash());
        let password_ok = verify_password(password, hash);
        let employee = match employee {
            Some(e) if password_ok && e.active => e,
            _ => {
                return Err(AppError::unauthorized(
                    "INVALID_CREDENTIALS",
                    INVALID_CREDENTIALS,
                ))
            }
        };

        session::delete_idle(db, now, Duration::minutes(idle_minutes)).await?;
        let token = new_token();
        session::insert(db, &hash_token(&token), employee.id, now).await?;
        Ok((token, employee))
    }

    /// FR-1.2: ends the session for `token`. Ending an unknown session is a no-op.
    pub async fn logout(db: &PgPool, token: &str) -> AppResult<()> {
        session::delete(db, &hash_token(token)).await?;
        Ok(())
    }

    /// Resolves the session cookie to the current user and records activity.
    ///
    /// - unknown token, or the account was disabled: 401 UNAUTHENTICATED;
    /// - idle for more than `idle_minutes`: the session is deleted and the
    ///   call fails with 401 SESSION_EXPIRED (NFR-4.3).
    pub async fn current_user(
        db: &PgPool,
        token: &str,
        now: DateTime<Utc>,
        idle_minutes: i64,
    ) -> AppResult<CurrentUser> {
        let token_hash = hash_token(token);
        let row = session::find(db, &token_hash)
            .await?
            .ok_or_else(AppError::unauthenticated)?;
        if !row.active {
            session::delete(db, &token_hash).await?;
            return Err(AppError::unauthenticated());
        }
        if is_idle_expired(row.last_seen_at, now, idle_minutes) {
            session::delete(db, &token_hash).await?;
            return Err(AppError::unauthorized(
                "SESSION_EXPIRED",
                "Your session expired. Please log in again.",
            ));
        }
        session::touch(db, &token_hash, now).await?;
        Ok(CurrentUser {
            user_id: row.user_id,
            username: row.username,
            role: Role::parse(&row.role).unwrap_or(Role::Worker),
            worker_id: row.worker_id,
        })
    }

    /// Builds the `/api/me` view for an account.
    pub async fn me_view(db: &PgPool, user_id: i64) -> AppResult<MeView> {
        let employee = Employee::find_by_id(db, user_id)
            .await?
            .ok_or_else(AppError::unauthenticated)?;
        let worker = sqlx::query_as::<_, (i64, String, String, Option<i32>)>(
            "SELECT id, first_name, last_name, weekly_hour_cap FROM workers WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(db)
        .await?;
        Ok(MeView {
            id: employee.id,
            username: employee.username.clone(),
            role: employee.role(),
            worker_id: worker.as_ref().map(|w| w.0),
            worker: worker.map(|(_, first_name, last_name, hour_cap)| MeWorker {
                first_name,
                last_name,
                hour_cap,
            }),
        })
    }
}

/// True when a session last seen at `last_seen` has been idle for more than
/// `idle_minutes` at `now`. Exactly `idle_minutes` is still valid.
pub fn is_idle_expired(last_seen: DateTime<Utc>, now: DateTime<Utc>, idle_minutes: i64) -> bool {
    now - last_seen > Duration::minutes(idle_minutes)
}

/// Hashes a password with argon2id and a random salt (NFR-4.1).
pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|err| {
            tracing::error!(error = %err, "password hashing failed");
            AppError::internal()
        })
}

/// Checks a password against a stored PHC hash string.
pub fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

/// SHA-256 (hex) of a session token or kiosk key; only this is stored.
pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// A new random 256-bit session token, hex encoded.
fn new_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn dummy_hash() -> &'static str {
    static DUMMY: OnceLock<String> = OnceLock::new();
    DUMMY.get_or_init(|| hash_password("not-a-real-password").unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn password_hash_is_salted_and_verifies() {
        let a = hash_password("secret").unwrap();
        let b = hash_password("secret").unwrap();
        assert_ne!(a, b, "a random salt gives different hashes");
        assert!(a.starts_with("$argon2id$"));
        assert!(verify_password("secret", &a));
        assert!(!verify_password("Secret", &a));
        assert!(!verify_password("secret", "not a hash"));
    }

    #[test]
    fn token_hash_is_sha256_hex() {
        assert_eq!(
            hash_token("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(new_token().len(), 64);
        assert_ne!(new_token(), new_token());
    }

    #[test]
    fn idle_timeout_boundaries() {
        let seen = Utc.with_ymd_and_hms(2026, 12, 7, 14, 0, 0).unwrap();
        assert!(!is_idle_expired(seen, seen + Duration::minutes(29), 30));
        assert!(!is_idle_expired(seen, seen + Duration::minutes(30), 30));
        assert!(is_idle_expired(
            seen,
            seen + Duration::minutes(30) + Duration::seconds(1),
            30
        ));
    }

    #[test]
    fn require_allows_listed_roles_only() {
        let user = CurrentUser {
            user_id: 1,
            username: "super".into(),
            role: Role::Supervisor,
            worker_id: None,
        };
        assert!(user.require(&[Role::Supervisor, Role::Manager]).is_ok());
        let err = user.require(&[Role::Manager]).unwrap_err();
        assert_eq!(err.code, "NOT_AUTHORIZED");
        assert_eq!(err.message, "Not authorized");
    }
}
