//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! `AccountController` «control»: Manage User Accounts (UC-22) and Set Hour
//! Caps (UC-23). FR-1.5–1.7, FR-1.9–1.10, FR-5.2. Every method is for a
//! Manager; the handler checks the role.

use sqlx::{PgConnection, PgPool};

use crate::{
    control::auth_controller::hash_password,
    entity::{
        employee::{AccountView, Employee, Role},
        session,
        worker::{NewWorker, Worker, WorkerView},
    },
    error::{is_unique_violation, AppError, AppResult},
};

/// Shortest initial password accepted (FR-1.5).
pub const MIN_PASSWORD_LEN: usize = 4;
/// Hour-cap range, matching the database CHECK (UC-23: a positive number).
pub const HOUR_CAP_RANGE: std::ops::RangeInclusive<i32> = 1..=80;

/// Editable worker-record fields. `None` leaves a field unchanged; for
/// `hour_cap`, `Some(None)` clears the cap.
#[derive(Clone, Debug, Default)]
pub struct WorkerPatch {
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: Option<String>,
    pub badge_id: Option<String>,
    pub hour_cap: Option<Option<i32>>,
    pub active: Option<bool>,
}

/// `AccountController` «control»: Manage User Accounts and Set Hour Caps.
/// Stateless; every method takes its inputs.
pub struct AccountController;

impl AccountController {
    /// Every account, with the linked worker record ID.
    pub async fn list_accounts(db: &PgPool) -> AppResult<Vec<AccountView>> {
        Ok(Employee::list_with_worker(db).await?)
    }

    /// FR-1.5: creates an active account from a username, initial password and role.
    /// 409 USERNAME_TAKEN when the username exists; 422 VALIDATION on bad input.
    pub async fn create_account(
        db: &PgPool,
        username: &str,
        password: &str,
        role: &str,
    ) -> AppResult<AccountView> {
        let username = username.trim();
        if username.is_empty() || username.len() > 64 || username.contains(char::is_whitespace) {
            return Err(validation(
                "Enter a username of up to 64 characters with no spaces.",
            ));
        }
        if password.chars().count() < MIN_PASSWORD_LEN {
            return Err(validation(format!(
                "The password must be at least {MIN_PASSWORD_LEN} characters."
            )));
        }
        let role = Role::parse(role)
            .ok_or_else(|| validation("The role must be worker, supervisor or manager."))?;
        if Employee::find_by_username(db, username).await?.is_some() {
            return Err(username_taken());
        }
        let hash = hash_password(password)?;
        let id = match Employee::insert(db, username, &hash, role).await {
            Ok(id) => id,
            Err(e) if is_unique_violation(&e, "users_username_key") => return Err(username_taken()),
            Err(e) => return Err(e.into()),
        };
        Self::account(db, id).await
    }

    /// FR-1.6: enables or disables an account. Disabling ends its sessions at
    /// once. A Manager cannot disable their own account.
    pub async fn set_account_active(
        tx: &mut PgConnection,
        actor_id: i64,
        account_id: i64,
        active: bool,
    ) -> AppResult<()> {
        if !active && actor_id == account_id {
            return Err(validation("You cannot disable your own account."));
        }
        Employee::set_active(&mut *tx, account_id, active).await?;
        if !active {
            session::delete_for_user(&mut *tx, account_id).await?;
        }
        Ok(())
    }

    /// FR-1.7: links an account to a worker record (`Some`) or unlinks it
    /// (`None`). One account ↔ one worker record: a worker record already linked
    /// to another account gives 409 WORKER_ALREADY_LINKED.
    pub async fn link_worker(
        tx: &mut PgConnection,
        account_id: i64,
        worker_id: Option<i64>,
    ) -> AppResult<()> {
        let Some(worker_id) = worker_id else {
            Worker::unlink_account(&mut *tx, account_id).await?;
            return Ok(());
        };
        let worker = Worker::find_by_id_for_update(&mut *tx, worker_id)
            .await?
            .ok_or_else(|| AppError::not_found("NOT_FOUND", "Worker record not found."))?;
        match worker.user_id {
            Some(linked) if linked == account_id => return Ok(()),
            Some(_) => return Err(already_linked()),
            None => {}
        }
        Worker::unlink_account(&mut *tx, account_id).await?;
        match Worker::link_account(&mut *tx, worker_id, account_id).await {
            Ok(()) => Ok(()),
            Err(e) if is_unique_violation(&e, "workers_user_id_key") => Err(already_linked()),
            Err(e) => Err(e.into()),
        }
    }

    /// `PATCH /api/accounts/:id`: applies `active` and/or the worker link in
    /// one transaction.
    pub async fn update_account(
        db: &PgPool,
        actor_id: i64,
        account_id: i64,
        active: Option<bool>,
        worker_id: Option<Option<i64>>,
    ) -> AppResult<AccountView> {
        let mut tx = db.begin().await?;
        let exists = sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE id = $1 FOR UPDATE")
            .bind(account_id)
            .fetch_optional(&mut *tx)
            .await?;
        if exists.is_none() {
            return Err(AppError::not_found("NOT_FOUND", "Account not found."));
        }
        if let Some(active) = active {
            Self::set_account_active(&mut tx, actor_id, account_id, active).await?;
        }
        if let Some(worker_id) = worker_id {
            Self::link_worker(&mut tx, account_id, worker_id).await?;
        }
        tx.commit().await?;
        Self::account(db, account_id).await
    }

    /// Every worker record, optionally only active or inactive ones.
    pub async fn list_workers(db: &PgPool, active: Option<bool>) -> AppResult<Vec<WorkerView>> {
        Ok(Worker::list(db, active)
            .await?
            .into_iter()
            .map(Into::into)
            .collect())
    }

    /// FR-1.9: creates an active worker record. 409 BADGE_TAKEN when the badge ID
    /// belongs to another worker record (FR-1.9.1).
    pub async fn create_worker(db: &PgPool, input: NewWorker) -> AppResult<WorkerView> {
        let input = NewWorker {
            first_name: required(&input.first_name, "first name")?,
            last_name: required(&input.last_name, "last name")?,
            email: valid_email(&input.email)?,
            badge_id: required(&input.badge_id, "badge ID")?,
            hour_cap: valid_cap(input.hour_cap)?,
        };
        if Worker::badge_taken(db, &input.badge_id, None).await? {
            return Err(badge_taken());
        }
        match Worker::insert(db, &input).await {
            Ok(w) => Ok(w.into()),
            Err(e) if is_unique_violation(&e, "workers_badge_id_key") => Err(badge_taken()),
            Err(e) => Err(e.into()),
        }
    }

    /// FR-1.9, FR-1.10, FR-5.2: edits a worker record, marks it active or
    /// inactive, or sets its weekly hour cap.
    pub async fn update_worker(db: &PgPool, id: i64, patch: WorkerPatch) -> AppResult<WorkerView> {
        let mut tx = db.begin().await?;
        let mut w = Worker::find_by_id_for_update(&mut *tx, id)
            .await?
            .ok_or_else(|| AppError::not_found("NOT_FOUND", "Worker record not found."))?;
        if let Some(v) = patch.first_name {
            w.first_name = required(&v, "first name")?;
        }
        if let Some(v) = patch.last_name {
            w.last_name = required(&v, "last name")?;
        }
        if let Some(v) = patch.email {
            w.email = valid_email(&v)?;
        }
        if let Some(v) = patch.badge_id {
            let badge = required(&v, "badge ID")?;
            if Worker::badge_taken(&mut *tx, &badge, Some(id)).await? {
                return Err(badge_taken());
            }
            w.badge_id = badge;
        }
        if let Some(cap) = patch.hour_cap {
            w.weekly_hour_cap = valid_cap(cap)?;
        }
        if let Some(active) = patch.active {
            w.active = active;
        }
        let saved = match Worker::save(&mut *tx, &w).await {
            Ok(saved) => saved,
            Err(e) if is_unique_violation(&e, "workers_badge_id_key") => return Err(badge_taken()),
            Err(e) => return Err(e.into()),
        };
        tx.commit().await?;
        Ok(saved.into())
    }

    async fn account(db: &PgPool, id: i64) -> AppResult<AccountView> {
        Employee::view(db, id)
            .await?
            .ok_or_else(|| AppError::not_found("NOT_FOUND", "Account not found."))
    }
}

fn validation(message: impl Into<String>) -> AppError {
    AppError::unprocessable("VALIDATION", message)
}

fn username_taken() -> AppError {
    AppError::conflict("USERNAME_TAKEN", "That username is already taken.")
}

fn badge_taken() -> AppError {
    AppError::conflict(
        "BADGE_TAKEN",
        "That badge ID belongs to another worker record.",
    )
}

fn already_linked() -> AppError {
    AppError::conflict(
        "WORKER_ALREADY_LINKED",
        "That worker record is already linked to another account.",
    )
}

fn required(value: &str, field: &str) -> AppResult<String> {
    let v = value.trim();
    if v.is_empty() {
        Err(validation(format!("Enter a {field}.")))
    } else {
        Ok(v.to_string())
    }
}

fn valid_email(value: &str) -> AppResult<String> {
    let v = value.trim();
    let ok = match v.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty() && domain.contains('.') && !v.contains(char::is_whitespace)
        }
        None => false,
    };
    if ok {
        Ok(v.to_string())
    } else {
        Err(validation("Enter a valid email address."))
    }
}

/// UC-23: the cap must be a positive number of hours (at most 80).
fn valid_cap(cap: Option<i32>) -> AppResult<Option<i32>> {
    match cap {
        Some(h) if !HOUR_CAP_RANGE.contains(&h) => Err(validation(
            "The weekly hour cap must be between 1 and 80 hours.",
        )),
        other => Ok(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hour_cap_boundaries() {
        assert!(valid_cap(Some(0)).is_err());
        assert_eq!(valid_cap(Some(1)).unwrap(), Some(1));
        assert_eq!(valid_cap(Some(80)).unwrap(), Some(80));
        assert!(valid_cap(Some(81)).is_err());
        assert!(valid_cap(Some(-5)).is_err());
        assert_eq!(valid_cap(None).unwrap(), None);
    }

    #[test]
    fn email_check() {
        assert!(valid_email("ana@example.com").is_ok());
        assert!(valid_email(" ana@example.com ").is_ok());
        assert!(valid_email("ana@example").is_err());
        assert!(valid_email("@example.com").is_err());
        assert!(valid_email("ana example@x.com").is_err());
    }

    #[test]
    fn required_trims() {
        assert_eq!(required("  Ana ", "first name").unwrap(), "Ana");
        assert_eq!(
            required("   ", "first name").unwrap_err().code,
            "VALIDATION"
        );
    }
}
