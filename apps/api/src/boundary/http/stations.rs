//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! Stations boundary (A4: stations are seeded at setup; no editor in the MVP).
//!
//! - `GET /api/stations` (any logged-in user) → `[{id, code, name, zone}]`

use axum::{extract::State, routing::get, Json, Router};
use serde::Serialize;

use crate::{boundary::http::extract::CurrentUser, error::AppResult, state::AppState};

pub fn routes() -> Router<AppState> {
    Router::new().route("/stations", get(list))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct StationView {
    id: i64,
    code: String,
    name: String,
    zone: String,
}

async fn list(
    State(state): State<AppState>,
    _user: CurrentUser,
) -> AppResult<Json<Vec<StationView>>> {
    let rows =
        sqlx::query_as::<_, StationView>("SELECT id, code, name, zone FROM stations ORDER BY code")
            .fetch_all(&state.db)
            .await?;
    Ok(Json(rows))
}
