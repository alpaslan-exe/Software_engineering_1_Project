//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! `AppError`: the one error shape every endpoint returns (ARCHITECTURE §4).
//!
//! ```json
//! { "error": { "code": "OVER_HOUR_CAP", "message": "...", "details": { ... } } }
//! ```
//! `code` is stable and the web client branches on it; `message` is the
//! user-facing text; `details` is optional.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

/// An API error: HTTP status, stable code, user-facing message, optional details.
#[derive(Debug, Clone, PartialEq)]
pub struct AppError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub details: Option<Value>,
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            details: None,
        }
    }

    /// Attaches a `details` object.
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// 400 BAD_REQUEST: malformed JSON or a missing field.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "BAD_REQUEST", message)
    }

    /// 401 with the given code (UNAUTHENTICATED, SESSION_EXPIRED, ...).
    pub fn unauthorized(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, code, message)
    }

    /// 401 UNAUTHENTICATED: no session cookie or an unknown session.
    pub fn unauthenticated() -> Self {
        Self::unauthorized("UNAUTHENTICATED", "Please log in.")
    }

    /// 403 with the given code (NOT_LINKED, NOT_A_PARTY, ...).
    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, code, message)
    }

    /// 403 NOT_AUTHORIZED with the exact FR-1.4 text.
    pub fn not_authorized() -> Self {
        Self::forbidden("NOT_AUTHORIZED", "Not authorized")
    }

    /// 404 with the given code (NOT_FOUND, UNKNOWN_BADGE).
    pub fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, code, message)
    }

    /// 409: the current state forbids the change.
    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, code, message)
    }

    /// 422: the input breaks a business rule.
    pub fn unprocessable(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, code, message)
    }

    /// 500 INTERNAL. The cause is logged by the caller, never sent to the client.
    pub fn internal() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "INTERNAL",
            "Something went wrong.",
        )
    }

    /// The JSON body sent to the client.
    pub fn body(&self) -> Value {
        let mut error = json!({ "code": self.code, "message": self.message });
        if let Some(details) = &self.details {
            error["details"] = details.clone();
        }
        json!({ "error": error })
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {}: {}",
            self.status.as_u16(),
            self.code,
            self.message
        )
    }
}

impl std::error::Error for AppError {}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body())).into_response()
    }
}

/// Database errors are logged and returned as a generic 500.
impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        tracing::error!(error = %err, "database error");
        Self::internal()
    }
}

/// True when `err` is a unique-constraint violation on the named constraint.
pub fn is_unique_violation(err: &sqlx::Error, constraint: &str) -> bool {
    match err {
        sqlx::Error::Database(db) => {
            db.code().as_deref() == Some("23505") && db.constraint() == Some(constraint)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_has_code_and_message_and_omits_empty_details() {
        let body = AppError::not_authorized().body();
        assert_eq!(
            body,
            json!({ "error": { "code": "NOT_AUTHORIZED", "message": "Not authorized" } })
        );
    }

    #[test]
    fn body_includes_details_when_set() {
        let err =
            AppError::conflict("OVER_HOUR_CAP", "Over cap").with_details(json!({ "capHours": 32 }));
        assert_eq!(err.status, StatusCode::CONFLICT);
        assert_eq!(err.body()["error"]["details"]["capHours"], 32);
    }

    #[test]
    fn database_errors_become_a_generic_500() {
        let err: AppError = sqlx::Error::RowNotFound.into();
        assert_eq!(err.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(err.code, "INTERNAL");
    }
}
