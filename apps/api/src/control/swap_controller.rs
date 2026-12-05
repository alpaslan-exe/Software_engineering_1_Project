//! Author: Yaseen (P3 Worker self-service & swaps)
//! SwapController (report 8.1): Request Shift Swap (UC-08), Respond to Swap Request (UC-09),
//! Approve Swap Request (UC-10). FR-4.1 to FR-4.5, NFR-3.2.
//!
//! Every multi-row change runs in ONE transaction (approval reassigns both shifts or neither).
//! Emails and realtime events are returned as [`Effects`] and sent by the HTTP handler after
//! commit. `now` is passed in so tests are deterministic (architecture doc §4).
//!
//! State machine: pending -> accepted (counterpart) -> approved / denied (supervisor);
//! also declined, canceled, stale.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};

use crate::control::p3_glue::{
    self as glue, conflict, db_err, forbidden, not_found, Effects, RoomKey,
};
use crate::entity::swap_request::{self, ShiftRef, SwapCore, SwapView};
use crate::error::AppError;

/// Id of a swap request (doc §8 `Vec<SwapId>`).
pub type SwapId = i64;

/// A coworker shift the requester may ask for (GET /api/swaps/candidates).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub shift_id: i64,
    pub worker_id: i64,
    pub worker_name: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub station_name: String,
}

#[derive(Debug, sqlx::FromRow)]
struct ShiftLockRow {
    id: i64,
    worker_id: Option<i64>,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    run_state: String,
}

#[derive(Debug, sqlx::FromRow)]
struct Contact {
    id: i64,
    email: String,
    first_name: String,
    user_id: Option<i64>,
}

/// What just happened to a swap (decides who is emailed and which events are published).
#[derive(Debug, Clone, Copy)]
enum Notify {
    Requested,
    Accepted,
    Declined,
    Canceled {
        by_requester: bool,
        was_accepted: bool,
    },
    Approved,
    Denied,
    Stale,
}

fn not_a_party() -> AppError {
    forbidden("NOT_A_PARTY", "This swap request is not yours.")
}
fn state_conflict(state: &str) -> AppError {
    conflict(
        "STATE_CONFLICT",
        format!("This request is already {state}, so that action is not possible."),
        None,
    )
}
fn not_holder(msg: &str) -> AppError {
    forbidden("NOT_SHIFT_HOLDER", msg)
}
fn not_swappable() -> AppError {
    conflict(
        "SHIFT_NOT_SWAPPABLE",
        "A swap needs two published shifts that have not started yet.",
        None,
    )
}

pub struct SwapController;

impl SwapController {
    // ------------------------------------------------------------ reads

    /// Coworkers' published, not-started shifts the worker could ask for (FR-4.1).
    /// 403 `NOT_SHIFT_HOLDER` if the offered shift is not the worker's. If the offered shift is
    /// itself not swappable (draft or started) the list is empty.
    pub async fn candidates(
        db: &PgPool,
        worker_id: i64,
        offered_shift_id: i64,
        now: DateTime<Utc>,
    ) -> Result<Vec<Candidate>, AppError> {
        let offered: Option<(Option<i64>, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT ss.worker_id, ss.starts_at, sr.state FROM scheduled_shifts ss \
             JOIN schedule_runs sr ON sr.id = ss.run_id WHERE ss.id = $1",
        )
        .bind(offered_shift_id)
        .fetch_optional(db)
        .await
        .map_err(db_err)?;
        match offered {
            Some((Some(w), starts_at, run_state)) if w == worker_id => {
                if run_state != "published" || starts_at <= now {
                    return Ok(vec![]);
                }
            }
            _ => return Err(not_holder("You can only swap a shift that is yours.")),
        }
        sqlx::query_as(
            "SELECT ss.id AS shift_id, ss.worker_id AS worker_id, w.first_name || ' ' || w.last_name AS worker_name, \
                    ss.starts_at, ss.ends_at, st.name AS station_name \
             FROM scheduled_shifts ss \
             JOIN schedule_runs sr ON sr.id = ss.run_id \
             JOIN workers w ON w.id = ss.worker_id \
             JOIN stations st ON st.id = ss.station_id \
             WHERE sr.state = 'published' AND ss.state = 'scheduled' AND ss.starts_at > $1 \
               AND ss.worker_id <> $2 AND w.active \
             ORDER BY ss.starts_at, ss.id LIMIT 200",
        )
        .bind(now)
        .bind(worker_id)
        .fetch_all(db)
        .await
        .map_err(db_err)
    }

    /// The worker's own swaps as `(outgoing, incoming)`, all states, newest first.
    pub async fn list_for_worker(
        db: &PgPool,
        worker_id: i64,
    ) -> Result<(Vec<SwapView>, Vec<SwapView>), AppError> {
        let mut conn = db.acquire().await.map_err(db_err)?;
        swap_request::list_for_worker(&mut conn, worker_id, false)
            .await
            .map_err(db_err)
    }

    /// The supervisor queue: accepted swaps waiting for a decision, oldest first.
    pub async fn queue(db: &PgPool) -> Result<Vec<SwapView>, AppError> {
        let mut conn = db.acquire().await.map_err(db_err)?;
        swap_request::list_by_state(&mut conn, "accepted")
            .await
            .map_err(db_err)
    }

    // ------------------------------------------------------------ worker actions

    /// Opens a swap request (FR-4.1). Both shifts are locked in id order (no deadlocks).
    /// Errors: 404 `NOT_FOUND`; 403 `NOT_SHIFT_HOLDER` (FR-4.1.1); 409 `SHIFT_NOT_SWAPPABLE` when a
    /// shift is in a draft run or has already started (FR-4.1.2). Emails the counterpart (FR-4.1.3).
    pub async fn request(
        db: &PgPool,
        requester_worker_id: i64,
        offered_shift_id: i64,
        wanted_shift_id: i64,
        now: DateTime<Utc>,
    ) -> Result<(SwapView, Effects), AppError> {
        let mut tx = db.begin().await.map_err(db_err)?;
        let rows = lock_shifts(&mut tx, offered_shift_id, wanted_shift_id).await?;
        let (Some(offered), Some(wanted)) =
            (pick(&rows, offered_shift_id), pick(&rows, wanted_shift_id))
        else {
            return Err(not_found("Shift not found."));
        };
        if offered.worker_id != Some(requester_worker_id) {
            return Err(not_holder("You can only swap a shift that is yours."));
        }
        let counterpart = match wanted.worker_id {
            Some(w) if w != requester_worker_id => w,
            _ => return Err(not_holder("That shift is not held by a coworker.")),
        };
        for s in [offered, wanted] {
            if s.run_state != "published" || s.starts_at <= now {
                return Err(not_swappable());
            }
        }
        let id = swap_request::insert(
            &mut tx,
            requester_worker_id,
            counterpart,
            offered_shift_id,
            wanted_shift_id,
        )
        .await
        .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        Self::finish(db, id, Notify::Requested).await
    }

    /// Counterpart accepts: pending -> accepted, joins the supervisor queue (FR-4.2, FR-4.2.2).
    pub async fn accept(
        db: &PgPool,
        worker_id: i64,
        swap_id: SwapId,
        now: DateTime<Utc>,
    ) -> Result<(SwapView, Effects), AppError> {
        let mut tx = db.begin().await.map_err(db_err)?;
        let core = lock_swap(&mut tx, swap_id).await?;
        if core.counterpart_worker_id != worker_id {
            return Err(not_a_party());
        }
        if core.state != "pending" {
            return Err(state_conflict(&core.state));
        }
        swap_request::mark_accepted(&mut tx, swap_id, now)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        Self::finish(db, swap_id, Notify::Accepted).await
    }

    /// Counterpart declines: pending -> declined, both shifts unchanged (FR-4.2.1).
    pub async fn decline(
        db: &PgPool,
        worker_id: i64,
        swap_id: SwapId,
        now: DateTime<Utc>,
    ) -> Result<(SwapView, Effects), AppError> {
        let mut tx = db.begin().await.map_err(db_err)?;
        let core = lock_swap(&mut tx, swap_id).await?;
        if core.counterpart_worker_id != worker_id {
            return Err(not_a_party());
        }
        if core.state != "pending" {
            return Err(state_conflict(&core.state));
        }
        swap_request::mark_decided(&mut tx, swap_id, "declined", None, None, now)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        Self::finish(db, swap_id, Notify::Declined).await
    }

    /// Cancel (FR-4.4): the requester while pending or accepted; the counterpart after accepting.
    /// Both only before approval.
    pub async fn cancel(
        db: &PgPool,
        worker_id: i64,
        swap_id: SwapId,
        now: DateTime<Utc>,
    ) -> Result<(SwapView, Effects), AppError> {
        let mut tx = db.begin().await.map_err(db_err)?;
        let core = lock_swap(&mut tx, swap_id).await?;
        let is_requester = core.requester_worker_id == worker_id;
        let is_counterpart = core.counterpart_worker_id == worker_id;
        if !is_requester && !is_counterpart {
            return Err(not_a_party());
        }
        let allowed = (is_requester && matches!(core.state.as_str(), "pending" | "accepted"))
            || (is_counterpart && core.state == "accepted");
        if !allowed {
            return Err(state_conflict(&core.state));
        }
        swap_request::mark_decided(&mut tx, swap_id, "canceled", None, None, now)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        Self::finish(
            db,
            swap_id,
            Notify::Canceled {
                by_requester: is_requester,
                was_accepted: core.state == "accepted",
            },
        )
        .await
    }

    // ------------------------------------------------------------ supervisor actions

    /// Supervisor approves an accepted swap (FR-4.3).
    ///
    /// Outcomes (all HTTP 200 with the swap in its final state):
    /// * `approved`: both shifts reassigned in one transaction (FR-4.3.2, NFR-3.2); any other open
    ///   request on either shift is marked `stale` (FR-4.5).
    /// * `denied` with `denyReason`: either worker would exceed the weekly cap or hold two overlapping
    ///   shifts after the swap (FR-4.3.1), or a shift has already started.
    /// * `stale`: a shift no longer belongs to the worker who offered it (FR-4.5).
    ///
    /// 409 `STATE_CONFLICT` if the swap is not `accepted`.
    pub async fn approve(
        db: &PgPool,
        supervisor_user_id: i64,
        swap_id: SwapId,
        now: DateTime<Utc>,
    ) -> Result<(SwapView, Effects), AppError> {
        let mut tx = db.begin().await.map_err(db_err)?;
        let core = lock_swap(&mut tx, swap_id).await?;
        if core.state != "accepted" {
            return Err(state_conflict(&core.state));
        }
        let rows = lock_shifts(&mut tx, core.offered_shift_id, core.wanted_shift_id).await?;
        let (Some(offered), Some(wanted)) = (
            pick(&rows, core.offered_shift_id),
            pick(&rows, core.wanted_shift_id),
        ) else {
            return Err(not_found("Shift not found."));
        };

        // FR-4.5: a shift changed hands since the request was opened.
        if offered.worker_id != Some(core.requester_worker_id)
            || wanted.worker_id != Some(core.counterpart_worker_id)
        {
            return Self::conclude(db, tx, swap_id, "stale", None, None, now, Notify::Stale).await;
        }
        // A shift that already started cannot be traded.
        if offered.run_state != "published"
            || wanted.run_state != "published"
            || offered.starts_at <= now
            || wanted.starts_at <= now
        {
            return Self::conclude(
                db,
                tx,
                swap_id,
                "denied",
                Some("A shift in this swap has already started."),
                Some(supervisor_user_id),
                now,
                Notify::Denied,
            )
            .await;
        }
        // FR-4.3.1: re-check cap and overlap for BOTH workers as they would be after the swap.
        let mut broken =
            Self::rule_violation(&mut tx, core.requester_worker_id, wanted, offered.id).await?;
        if broken.is_none() {
            broken = Self::rule_violation(&mut tx, core.counterpart_worker_id, offered, wanted.id)
                .await?;
        }
        if let Some(reason) = broken {
            return Self::conclude(
                db,
                tx,
                swap_id,
                "denied",
                Some(reason.as_str()),
                Some(supervisor_user_id),
                now,
                Notify::Denied,
            )
            .await;
        }

        // FR-4.3.2 / NFR-3.2: reassign both shifts in this one transaction.
        for (shift_id, new_worker) in [
            (offered.id, core.counterpart_worker_id),
            (wanted.id, core.requester_worker_id),
        ] {
            sqlx::query(
                "UPDATE scheduled_shifts SET worker_id = $1, updated_at = $3 WHERE id = $2",
            )
            .bind(new_worker)
            .bind(shift_id)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }
        swap_request::mark_decided(
            &mut tx,
            swap_id,
            "approved",
            None,
            Some(supervisor_user_id),
            now,
        )
        .await
        .map_err(db_err)?;
        let stale_ids = Self::mark_stale_for_shifts(&mut tx, &[offered.id, wanted.id]).await?;
        let shift_ids = [offered.id, wanted.id];
        tx.commit().await.map_err(db_err)?;

        let (view, mut fx) = Self::finish(db, swap_id, Notify::Approved).await?;
        fx.event(
            RoomKey::Schedule,
            "shifts.reassigned",
            json!({ "shiftIds": shift_ids }),
        );
        fx.merge(Self::stale_effects(db, &stale_ids).await?);
        Ok((view, fx))
    }

    /// Supervisor denies an accepted swap; both shifts stay as they are (FR-4.3.3).
    pub async fn deny(
        db: &PgPool,
        supervisor_user_id: i64,
        swap_id: SwapId,
        now: DateTime<Utc>,
    ) -> Result<(SwapView, Effects), AppError> {
        let mut tx = db.begin().await.map_err(db_err)?;
        let core = lock_swap(&mut tx, swap_id).await?;
        if core.state != "accepted" {
            return Err(state_conflict(&core.state));
        }
        Self::conclude(
            db,
            tx,
            swap_id,
            "denied",
            None,
            Some(supervisor_user_id),
            now,
            Notify::Denied,
        )
        .await
    }

    // ------------------------------------------------------------ shared interface (doc §8)

    /// Marks every pending or accepted swap that involves one of `shift_ids` as `stale` (FR-4.5) and
    /// returns their ids. Runs inside the caller's transaction. Used by P3's approval and by P4's
    /// time-off approval. The caller must send the notifications AFTER commit with
    /// [`SwapController::stale_effects`].
    pub async fn mark_stale_for_shifts(
        conn: &mut PgConnection,
        shift_ids: &[i64],
    ) -> Result<Vec<SwapId>, AppError> {
        let rows: Vec<(i64,)> = sqlx::query_as(
            "UPDATE swap_requests SET state = 'stale', decided_at = now() \
             WHERE state IN ('pending','accepted') AND (offered_shift_id = ANY($1) OR wanted_shift_id = ANY($1)) \
             RETURNING id",
        )
        .bind(shift_ids)
        .fetch_all(&mut *conn)
        .await
        .map_err(db_err)?;
        Ok(rows.into_iter().map(|(id,)| id).collect())
    }

    /// Emails both workers and publishes events for swaps that were just marked stale (FR-4.5).
    /// Call after the transaction that marked them has committed.
    pub async fn stale_effects(db: &PgPool, swap_ids: &[SwapId]) -> Result<Effects, AppError> {
        let mut fx = Effects::default();
        for id in swap_ids {
            let view = Self::load_view(db, *id).await?;
            fx.merge(Self::effects_for(db, &view, Notify::Stale).await?);
        }
        Ok(fx)
    }

    // ------------------------------------------------------------ helpers

    /// Would `worker_id`, after swapping (gets `gets`, gives `gives_id`), hold two overlapping shifts
    /// or exceed the weekly cap? Returns the reason text if so.
    async fn rule_violation(
        conn: &mut PgConnection,
        worker_id: i64,
        gets: &ShiftLockRow,
        gives_id: i64,
    ) -> Result<Option<String>, AppError> {
        let tz = glue::org_tz();
        let (name, cap): (String, Option<i32>) = sqlx::query_as(
            "SELECT first_name || ' ' || last_name, weekly_hour_cap FROM workers WHERE id = $1",
        )
        .bind(worker_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db_err)?;
        if glue::find_overlap(
            &mut *conn,
            worker_id,
            gets.starts_at,
            gets.ends_at,
            &[gives_id],
        )
        .await?
        .is_some()
        {
            return Ok(Some(format!("{name} would hold two overlapping shifts.")));
        }
        if let Some(cap) = cap {
            let week = glue::week_start_for_instant(gets.starts_at, tz);
            let scheduled =
                glue::scheduled_minutes_in_week(&mut *conn, worker_id, week, &[gives_id]).await?;
            let gets_min = (gets.ends_at - gets.starts_at).num_minutes();
            if scheduled + gets_min > i64::from(cap) * 60 {
                return Ok(Some(format!(
                    "{name} would exceed their weekly hour cap of {cap} h."
                )));
            }
        }
        Ok(None)
    }

    /// Writes a final state, commits, and builds the notifications.
    #[allow(clippy::too_many_arguments)]
    async fn conclude(
        db: &PgPool,
        mut tx: Transaction<'static, Postgres>,
        swap_id: SwapId,
        state: &str,
        reason: Option<&str>,
        decided_by: Option<i64>,
        now: DateTime<Utc>,
        notify: Notify,
    ) -> Result<(SwapView, Effects), AppError> {
        swap_request::mark_decided(&mut tx, swap_id, state, reason, decided_by, now)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        Self::finish(db, swap_id, notify).await
    }

    async fn load_view(db: &PgPool, id: SwapId) -> Result<SwapView, AppError> {
        let mut conn = db.acquire().await.map_err(db_err)?;
        swap_request::fetch_view(&mut conn, id)
            .await
            .map_err(db_err)?
            .ok_or_else(|| not_found("Swap not found."))
    }

    async fn finish(
        db: &PgPool,
        id: SwapId,
        notify: Notify,
    ) -> Result<(SwapView, Effects), AppError> {
        let view = Self::load_view(db, id).await?;
        let fx = Self::effects_for(db, &view, notify).await?;
        Ok((view, fx))
    }

    /// Who gets which email (UC-08, UC-09, UC-10) and which events are published (doc §6).
    async fn effects_for(db: &PgPool, v: &SwapView, notify: Notify) -> Result<Effects, AppError> {
        let tz = glue::org_tz();
        let ids = vec![v.requester.worker_id, v.counterpart.worker_id];
        let contacts: Vec<Contact> =
            sqlx::query_as("SELECT id, email, first_name, user_id FROM workers WHERE id = ANY($1)")
                .bind(ids)
                .fetch_all(db)
                .await
                .map_err(db_err)?;
        let req = contacts.iter().find(|c| c.id == v.requester.worker_id);
        let cp = contacts.iter().find(|c| c.id == v.counterpart.worker_id);

        let line = |s: &ShiftRef| {
            format!(
                "{} at {}",
                glue::fmt_range_local(s.starts_at, s.ends_at, tz),
                s.station_name
            )
        };
        let summary = format!(
            "{} gives: {}\n{} gives: {}",
            v.requester.name,
            line(&v.offered),
            v.counterpart.name,
            line(&v.wanted)
        );
        let reason = v
            .deny_reason
            .as_deref()
            .map(|r| format!("\nReason: {r}"))
            .unwrap_or_default();

        let mut mails: Vec<(Option<&Contact>, String, String)> = Vec::new();
        let hi = |c: Option<&Contact>| c.map(|c| c.first_name.clone()).unwrap_or_default();
        match notify {
            Notify::Requested => mails.push((
                cp,
                format!("Shift swap request from {}", v.requester.name),
                format!("Hi {},\n\n{} asked to swap shifts with you.\n\n{summary}\n\nOpen your Swap Inbox in ShiftDeck to accept or decline.", hi(cp), v.requester.name),
            )),
            Notify::Accepted => mails.push((
                req,
                format!("{} accepted your swap request", v.counterpart.name),
                format!("Hi {},\n\n{} accepted your swap request. It now waits for a supervisor's approval.\n\n{summary}", hi(req), v.counterpart.name),
            )),
            Notify::Declined => mails.push((
                req,
                format!("{} declined your swap request", v.counterpart.name),
                format!("Hi {},\n\n{} declined your swap request. Both shifts are unchanged.\n\n{summary}", hi(req), v.counterpart.name),
            )),
            Notify::Canceled { by_requester, .. } => {
                let (to, who) = if by_requester { (cp, &v.requester.name) } else { (req, &v.counterpart.name) };
                mails.push((to, "A shift swap request was canceled".to_string(), format!("Hi {},\n\n{who} canceled the swap request. Both shifts are unchanged.\n\n{summary}", hi(to))));
            }
            Notify::Approved => {
                mails.push((req, "Your shift swap was approved".to_string(), format!("Hi {},\n\nYour swap was approved. Your new shift: {}.\n\n{summary}", hi(req), line(&v.wanted))));
                mails.push((cp, "Your shift swap was approved".to_string(), format!("Hi {},\n\nYour swap was approved. Your new shift: {}.\n\n{summary}", hi(cp), line(&v.offered))));
            }
            Notify::Denied => {
                mails.push((req, "Your shift swap was denied".to_string(), format!("Hi {},\n\nYour swap request was denied. Both shifts are unchanged.{reason}\n\n{summary}", hi(req))));
                mails.push((cp, "Your shift swap was denied".to_string(), format!("Hi {},\n\nThe swap request was denied. Both shifts are unchanged.{reason}\n\n{summary}", hi(cp))));
            }
            Notify::Stale => {
                for c in [req, cp] {
                    mails.push((c, "Your shift swap request is out of date".to_string(), format!("Hi {},\n\nA shift in this request was changed, so the request was closed. Both shifts are as they were.\n\n{summary}", hi(c))));
                }
            }
        }

        let mut fx = Effects::default();
        for (c, subject, body) in mails {
            if let Some(c) = c {
                fx.email(c.email.clone(), subject, body);
            }
        }
        for c in [req, cp].into_iter().flatten() {
            if let Some(uid) = c.user_id {
                fx.event(
                    RoomKey::User(uid),
                    "swap.updated",
                    json!({ "swapId": v.id }),
                );
                if matches!(notify, Notify::Approved | Notify::Stale) {
                    fx.event(RoomKey::User(uid), "schedule.changed", json!({}));
                }
            }
        }
        let touches_queue = matches!(
            notify,
            Notify::Accepted | Notify::Approved | Notify::Denied | Notify::Stale
        ) || matches!(
            notify,
            Notify::Canceled {
                was_accepted: true,
                ..
            }
        );
        if touches_queue {
            fx.event(
                RoomKey::RoleSupervisor,
                "queue.changed",
                json!({ "kind": "swap", "id": v.id }),
            );
        }
        Ok(fx)
    }
}

/// Locks a swap row, or 404.
async fn lock_swap(conn: &mut PgConnection, id: SwapId) -> Result<SwapCore, AppError> {
    swap_request::lock(&mut *conn, id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| not_found("Swap request not found."))
}

/// Locks the two shifts in id order (prevents deadlocks between concurrent swaps and claims).
async fn lock_shifts(
    conn: &mut PgConnection,
    a: i64,
    b: i64,
) -> Result<Vec<ShiftLockRow>, AppError> {
    sqlx::query_as(
        "SELECT ss.id, ss.worker_id, ss.starts_at, ss.ends_at, sr.state AS run_state \
         FROM scheduled_shifts ss JOIN schedule_runs sr ON sr.id = ss.run_id \
         WHERE ss.id = ANY($1) ORDER BY ss.id FOR UPDATE OF ss",
    )
    .bind(vec![a, b])
    .fetch_all(&mut *conn)
    .await
    .map_err(db_err)
}

fn pick(rows: &[ShiftLockRow], id: i64) -> Option<&ShiftLockRow> {
    rows.iter().find(|r| r.id == id)
}
