//! Author: Yaseen (P3 Worker self-service & swaps)
//! AvailabilityController (report 8.1): Set Availability (UC-13, FR-3.6, FR-3.6.1).

use sqlx::PgPool;

use crate::control::p3_glue::{db_err, unprocessable};
use crate::entity::availability::{self, Availability, AvailabilityInput};
use crate::error::AppError;

pub struct AvailabilityController;

impl AvailabilityController {
    /// The worker's windows (GET /api/me/availability).
    pub async fn get(db: &PgPool, worker_id: i64) -> Result<Vec<Availability>, AppError> {
        let mut conn = db.acquire().await.map_err(db_err)?;
        availability::list(&mut conn, worker_id)
            .await
            .map_err(db_err)
    }

    /// Replaces ALL of the worker's windows (PUT /api/me/availability).
    ///
    /// Errors: 422 `END_NOT_AFTER_START` with `details.index` (FR-3.6.1);
    /// 422 `VALIDATION` for a weekday outside 1-7 or an unknown preference.
    /// Nothing is changed if any window is invalid.
    pub async fn replace(
        db: &PgPool,
        worker_id: i64,
        items: Vec<AvailabilityInput>,
    ) -> Result<Vec<Availability>, AppError> {
        for (i, w) in items.iter().enumerate() {
            let at = Some(serde_json::json!({ "index": i }));
            if !(1..=7).contains(&w.weekday) {
                return Err(unprocessable(
                    "VALIDATION",
                    "Day of week must be 1 (Monday) to 7 (Sunday).",
                    at,
                ));
            }
            if !matches!(
                w.preference.as_str(),
                "preferred" | "available" | "unavailable"
            ) {
                return Err(unprocessable(
                    "VALIDATION",
                    "Preference must be preferred, available or unavailable.",
                    at,
                ));
            }
            if w.end_time <= w.start_time {
                return Err(unprocessable(
                    "END_NOT_AFTER_START",
                    "End time must be after start time.",
                    at,
                ));
            }
        }
        let mut tx = db.begin().await.map_err(db_err)?;
        availability::delete_all(&mut tx, worker_id)
            .await
            .map_err(db_err)?;
        for w in &items {
            availability::insert(&mut tx, worker_id, w)
                .await
                .map_err(db_err)?;
        }
        let saved = availability::list(&mut tx, worker_id)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        Ok(saved)
    }
}
