//! Owner: P3 Worker self-service & swaps (Yaseen). Interface stub from the P4
//! skeleton (ARCHITECTURE §8) so time-off approval can build against it; P3
//! replaces the body and adds the rest of SwapController.

use sqlx::PgConnection;

use crate::error::AppResult;

/// `SwapController` «control»: Request Shift Swap, Respond to Swap Request,
/// Approve Swap Request.
pub struct SwapController;

impl SwapController {
    /// FR-4.5: marks every open swap request on any of `shift_ids` as `stale`
    /// and returns their IDs. Runs inside the caller's transaction.
    ///
    /// Stub: returns `Ok(vec![])` until P3 implements it.
    pub async fn mark_stale_for_shifts(
        _tx: &mut PgConnection,
        _shift_ids: &[i64],
    ) -> AppResult<Vec<i64>> {
        Ok(vec![])
    }
}
