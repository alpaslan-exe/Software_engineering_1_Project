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
