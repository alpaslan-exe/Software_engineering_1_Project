//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! `Employee` entity (table `users`): an account with exactly one role (FR-1.3).

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgExecutor;

/// The three roles (FR-1.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Worker,
    Supervisor,
    Manager,
}

impl Role {
    /// Parses the database / JSON spelling (`worker`, `supervisor`, `manager`).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "worker" => Some(Role::Worker),
            "supervisor" => Some(Role::Supervisor),
            "manager" => Some(Role::Manager),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Worker => "worker",
            Role::Supervisor => "supervisor",
            Role::Manager => "manager",
        }
    }
}

/// One row of `users`.
#[derive(Clone, Debug, sqlx::FromRow)]
pub struct Employee {
    pub id: i64,
    pub username: String,
    pub password_hash: String,
    pub role: String,
    pub active: bool,
    pub created_at: DateTime<Utc>,
}

impl Employee {
    /// The account's role. The CHECK constraint guarantees one of the three.
    pub fn role(&self) -> Role {
        Role::parse(&self.role).unwrap_or(Role::Worker)
    }

    pub async fn find_by_username<'e>(
        ex: impl PgExecutor<'e>,
        username: &str,
    ) -> Result<Option<Employee>, sqlx::Error> {
        sqlx::query_as::<_, Employee>("SELECT * FROM users WHERE username = $1")
            .bind(username)
            .fetch_optional(ex)
            .await
    }

    pub async fn find_by_id<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
    ) -> Result<Option<Employee>, sqlx::Error> {
        sqlx::query_as::<_, Employee>("SELECT * FROM users WHERE id = $1")
            .bind(id)
            .fetch_optional(ex)
            .await
    }

    /// Every account with its linked worker record, by username.
    pub async fn list_with_worker<'e>(
        ex: impl PgExecutor<'e>,
    ) -> Result<Vec<AccountView>, sqlx::Error> {
        sqlx::query_as::<_, AccountView>(
            "SELECT u.id, u.username, u.role, u.active, w.id AS worker_id
               FROM users u LEFT JOIN workers w ON w.user_id = u.id
              ORDER BY u.username",
        )
        .fetch_all(ex)
        .await
    }

    /// One account with its linked worker record.
    pub async fn view<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
    ) -> Result<Option<AccountView>, sqlx::Error> {
        sqlx::query_as::<_, AccountView>(
            "SELECT u.id, u.username, u.role, u.active, w.id AS worker_id
               FROM users u LEFT JOIN workers w ON w.user_id = u.id
              WHERE u.id = $1",
        )
        .bind(id)
        .fetch_optional(ex)
        .await
    }

    /// Inserts a new, active account (FR-1.5).
    pub async fn insert<'e>(
        ex: impl PgExecutor<'e>,
        username: &str,
        password_hash: &str,
        role: Role,
    ) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar::<_, i64>(
            "INSERT INTO users (username, password_hash, role) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(username)
        .bind(password_hash)
        .bind(role.as_str())
        .fetch_one(ex)
        .await
    }

    /// Enables or disables an account (FR-1.6).
    pub async fn set_active<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
        active: bool,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE users SET active = $2 WHERE id = $1")
            .bind(id)
            .bind(active)
            .execute(ex)
            .await
            .map(|_| ())
    }
}

/// The API view of an account (`GET /api/accounts`).
#[derive(Clone, Debug, Serialize, PartialEq, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: i64,
    pub username: String,
    pub role: String,
    pub active: bool,
    pub worker_id: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_round_trips() {
        for role in [Role::Worker, Role::Supervisor, Role::Manager] {
            assert_eq!(Role::parse(role.as_str()), Some(role));
        }
        assert_eq!(Role::parse("admin"), None);
    }
}
