//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! Demand templates boundary (FR-5.1; Schedule Builder template picker).
//!
//! - `GET /api/demand-templates` (Manager) → `[{id, name, effectiveFrom, effectiveTo, slotCount}]`
//! - `GET /api/demand-templates/:id` (Manager) → `{id, name, effectiveFrom, effectiveTo, slots: [...]}`; 404
//!
//! Creating and editing templates (`POST`, `PUT`) is Tier B; the seeded
//! "Standard week" template covers the demo.

use axum::{
    extract::{Path, State},
    routing::get,
    Json, Router,
};
use serde::Serialize;

use crate::{
    boundary::http::extract::{CurrentUser, Role},
    entity::demand_template::{DemandSlot, DemandTemplate, TemplateSummary},
    error::{AppError, AppResult},
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/demand-templates", get(list))
        .route("/demand-templates/:id", get(detail))
}

async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<Json<Vec<TemplateSummary>>> {
    user.require(&[Role::Manager])?;
    Ok(Json(DemandTemplate::list(&state.db).await?))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TemplateDetail {
    #[serde(flatten)]
    template: DemandTemplate,
    slots: Vec<DemandSlot>,
}

async fn detail(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<Json<TemplateDetail>> {
    user.require(&[Role::Manager])?;
    let template = DemandTemplate::find(&state.db, id)
        .await?
        .ok_or_else(|| AppError::not_found("NOT_FOUND", "Template not found."))?;
    let slots = DemandTemplate::slots(&state.db, id).await?;
    Ok(Json(TemplateDetail { template, slots }))
}
