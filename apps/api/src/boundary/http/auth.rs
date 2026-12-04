//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! Log In / Log Out / current user (UC-01, FR-1.1–1.3, FR-1.12, NFR-4.3).
//!
//! - `POST /api/auth/login` `{username, password}` → 200 me view + `Set-Cookie: sd_session`
//! - `POST /api/auth/logout` → 204, cookie cleared
//! - `GET /api/me` → me view; 401 SESSION_EXPIRED after 30 idle minutes

use axum::{
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use chrono::Utc;
use serde::Deserialize;

use crate::{
    boundary::http::extract::{ApiJson, CurrentUser, SESSION_COOKIE},
    control::auth_controller::{AuthController, MeView},
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/me", get(me))
}

#[derive(Deserialize)]
struct LoginBody {
    username: String,
    password: String,
}

async fn login(
    State(state): State<AppState>,
    jar: CookieJar,
    ApiJson(body): ApiJson<LoginBody>,
) -> AppResult<(CookieJar, Json<MeView>)> {
    let (token, employee) = AuthController::login(
        &state.db,
        &body.username,
        &body.password,
        Utc::now(),
        state.cfg.session_idle_minutes,
    )
    .await?;
    let view = AuthController::me_view(&state.db, employee.id).await?;
    let cookie = Cookie::build((SESSION_COOKIE, token))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(state.cfg.is_production())
        .build();
    Ok((jar.add(cookie), Json(view)))
}

async fn logout(State(state): State<AppState>, jar: CookieJar) -> AppResult<impl IntoResponse> {
    if let Some(cookie) = jar.get(SESSION_COOKIE) {
        AuthController::logout(&state.db, cookie.value()).await?;
    }
    let jar = jar.remove(Cookie::build(SESSION_COOKIE).path("/").build());
    Ok((StatusCode::NO_CONTENT, jar))
}

async fn me(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<MeView>> {
    Ok(Json(
        AuthController::me_view(&state.db, user.user_id).await?,
    ))
}
