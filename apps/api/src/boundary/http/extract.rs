//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! Request extractors shared by every route module (ARCHITECTURE §4, §8):
//!
//! - [`CurrentUser`]: the session behind the `sd_session` cookie (401 otherwise);
//!   call `user.require(&[Role::Supervisor])?` for the FR-1.4 role check.
//! - [`CurrentWorker`]: a logged-in account linked to a worker record
//!   (403 NOT_LINKED otherwise, FR-1.12).
//! - [`KioskAuth`]: the kiosk behind the `X-Kiosk-Key` header (NFR-4.5).
//! - [`ApiJson`]: `Json<T>` whose rejection is our 400 BAD_REQUEST shape.

use axum::{
    async_trait,
    extract::{FromRequest, FromRequestParts, Request},
    http::request::Parts,
    Json,
};
use axum_extra::extract::cookie::CookieJar;
use chrono::Utc;
use serde::de::DeserializeOwned;

use crate::{
    control::auth_controller::{hash_token, AuthController},
    error::AppError,
    state::AppState,
};

pub use crate::control::auth_controller::CurrentUser;
pub use crate::entity::employee::Role;

/// Name of the session cookie.
pub const SESSION_COOKIE: &str = "sd_session";
/// Header carrying the kiosk key.
pub const KIOSK_KEY_HEADER: &str = "x-kiosk-key";

#[async_trait]
impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar
            .get(SESSION_COOKIE)
            .map(|c| c.value().to_owned())
            .ok_or_else(AppError::unauthenticated)?;
        AuthController::current_user(
            &state.db,
            &token,
            Utc::now(),
            state.cfg.session_idle_minutes,
        )
        .await
    }
}

/// A logged-in account that is linked to a worker record.
#[derive(Clone, Debug)]
pub struct CurrentWorker {
    pub user: CurrentUser,
    pub worker_id: i64,
}

/// FR-1.12 wording.
pub const NOT_LINKED_MESSAGE: &str =
    "Your account is not linked to a worker record yet. Ask your manager.";

#[async_trait]
impl FromRequestParts<AppState> for CurrentWorker {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let user = CurrentUser::from_request_parts(parts, state).await?;
        match user.worker_id {
            Some(worker_id) => Ok(CurrentWorker { user, worker_id }),
            None => Err(AppError::forbidden("NOT_LINKED", NOT_LINKED_MESSAGE)),
        }
    }
}

/// The kiosk that sent a request, identified by its own key (NFR-4.5).
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct KioskAuth {
    pub kiosk_id: i64,
    pub station_id: i64,
}

#[async_trait]
impl FromRequestParts<AppState> for KioskAuth {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let invalid = || AppError::unauthorized("INVALID_KIOSK_KEY", "Invalid kiosk key");
        let key = parts
            .headers
            .get(KIOSK_KEY_HEADER)
            .and_then(|v| v.to_str().ok())
            .filter(|k| !k.is_empty())
            .ok_or_else(invalid)?;
        sqlx::query_as::<_, KioskAuth>(
            "SELECT id AS kiosk_id, station_id FROM kiosks WHERE key_hash = $1 AND active",
        )
        .bind(hash_token(key))
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(invalid)
    }
}

/// `Json<T>` that rejects malformed bodies with 400 BAD_REQUEST in our error shape.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApiJson<T>(pub T);

#[async_trait]
impl<T, S> FromRequest<S> for ApiJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, AppError> {
        Json::<T>::from_request(req, state)
            .await
            .map(|Json(v)| ApiJson(v))
            .map_err(|rejection| AppError::bad_request(rejection.body_text()))
    }
}

/// Serde helper for PATCH bodies: tells "field absent" (`None`) from
/// "field is null" (`Some(None)`). Use with `#[serde(default, deserialize_with = "double_option")]`.
pub fn double_option<'de, T, D>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    T: serde::Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    serde::Deserialize::deserialize(de).map(Some)
}
