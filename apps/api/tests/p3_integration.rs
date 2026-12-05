//! Author: Yaseen (P3 Worker self-service & swaps)
//!
//! Integration tests for P3 (architecture doc §7 "Integration tests on claims and swaps").
//! Each test gets a fresh database with the migrations applied (`#[sqlx::test]`, needs DATABASE_URL).
//! Controllers are called directly with a fixed `now`, so results are deterministic.
//!
//! Time frame used throughout: now = Mon 2026-12-07 15:00 UTC (10:00 Detroit). Shifts sit on
//! Tue 12-08 and Wed 12-09 (same Monday-Sunday week, ORG_TZ America/Detroit = UTC-5).
//!
//! ASSUMPTION: the API crate is named `shiftdeck_api` and exposes `pub mod control; pub mod entity;`
//! from lib.rs. Change the `use shiftdeck_api::...` lines if Alp named it differently.

use chrono::{DateTime, NaiveTime, TimeZone, Utc};
use shiftdeck_api::control::availability_controller::AvailabilityController;
use shiftdeck_api::control::shift_claim_controller::ShiftClaimController;
use shiftdeck_api::control::swap_controller::SwapController;
use shiftdeck_api::entity::availability::AvailabilityInput;
use sqlx::PgPool;

// ------------------------------------------------------------------ fixtures

fn at(day: u32, hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, day, hour, 0, 0).unwrap()
}
fn now() -> DateTime<Utc> {
    at(7, 15)
}

struct World {
    station: i64,
    published: i64,
    draft: i64,
    supervisor_user: i64,
}

async fn world(pool: &PgPool) -> World {
    let station: i64 = sqlx::query_scalar(
        "INSERT INTO stations (code, name) VALUES ('PACK', 'Packing') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let template: i64 = sqlx::query_scalar(
        "INSERT INTO demand_templates (name, effective_from, effective_to) VALUES ('t', DATE '2026-01-01', DATE '2026-12-31') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let published: i64 = sqlx::query_scalar(
        "INSERT INTO schedule_runs (template_id, week_start, state, inputs_hash) VALUES ($1, DATE '2026-12-07', 'published', 'h') RETURNING id",
    )
    .bind(template)
    .fetch_one(pool)
    .await
    .unwrap();
    let draft: i64 = sqlx::query_scalar(
        "INSERT INTO schedule_runs (template_id, week_start, state, inputs_hash) VALUES ($1, DATE '2026-12-07', 'draft', 'h') RETURNING id",
    )
    .bind(template)
    .fetch_one(pool)
    .await
    .unwrap();
    let supervisor_user: i64 =
        sqlx::query_scalar("INSERT INTO users (username, password_hash, role) VALUES ('sup', 'x', 'supervisor') RETURNING id")
            .fetch_one(pool)
            .await
            .unwrap();
    World {
        station,
        published,
        draft,
        supervisor_user,
    }
}

async fn worker(pool: &PgPool, first: &str, cap: Option<i32>) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO workers (first_name, last_name, email, badge_id, weekly_hour_cap) VALUES ($1, 'Tester', $2, $3, $4) RETURNING id",
    )
    .bind(first)
    .bind(format!("{}@example.test", first.to_lowercase()))
    .bind(format!("B-{first}"))
    .bind(cap)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn shift(
    pool: &PgPool,
    run: i64,
    station: i64,
    worker: Option<i64>,
    s: DateTime<Utc>,
    e: DateTime<Utc>,
) -> i64 {
    let state = if worker.is_some() {
        "scheduled"
    } else {
        "open"
    };
    sqlx::query_scalar(
        "INSERT INTO scheduled_shifts (run_id, station_id, worker_id, starts_at, ends_at, state) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(run)
    .bind(station)
    .bind(worker)
    .bind(s)
    .bind(e)
    .bind(state)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn holder(pool: &PgPool, shift_id: i64) -> Option<i64> {
    sqlx::query_scalar::<_, Option<i64>>("SELECT worker_id FROM scheduled_shifts WHERE id = $1")
        .bind(shift_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn swap_state(pool: &PgPool, swap_id: i64) -> String {
    sqlx::query_scalar("SELECT state FROM swap_requests WHERE id = $1")
        .bind(swap_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Ava (A) holds sa = Tue 14-22 UTC (8 h); Bea (B) holds sb = Wed 14-22 UTC (8 h); both in the published run.
async fn pair(pool: &PgPool, w: &World, cap_a: i32, cap_b: i32) -> (i64, i64, i64, i64) {
    let a = worker(pool, "Ava", Some(cap_a)).await;
    let b = worker(pool, "Bea", Some(cap_b)).await;
    let sa = shift(pool, w.published, w.station, Some(a), at(8, 14), at(8, 22)).await;
    let sb = shift(pool, w.published, w.station, Some(b), at(9, 14), at(9, 22)).await;
    (a, b, sa, sb)
}

// ------------------------------------------------------------------ claims (UC-07, FR-3.3)

#[sqlx::test]
async fn p3_it_01_claim_open_shift_succeeds(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(40)).await;
    let open = shift(&pool, w.published, w.station, None, at(9, 14), at(9, 18)).await;
    let (item, fx) = ShiftClaimController::claim(&pool, a, open, now())
        .await
        .unwrap();
    assert_eq!(item.id, open);
    assert_eq!(item.state, "scheduled");
    assert_eq!(holder(&pool, open).await, Some(a));
    assert_eq!(fx.events.len(), 1); // open_shift.claimed
}

#[sqlx::test]
async fn p3_it_02_claim_already_claimed(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(40)).await;
    let b = worker(&pool, "Bea", Some(40)).await;
    let open = shift(&pool, w.published, w.station, None, at(9, 14), at(9, 18)).await;
    ShiftClaimController::claim(&pool, a, open, now())
        .await
        .unwrap();
    let err = ShiftClaimController::claim(&pool, b, open, now())
        .await
        .unwrap_err();
    assert_eq!(err.code.to_string(), "ALREADY_CLAIMED");
    assert_eq!(holder(&pool, open).await, Some(a));
}

#[sqlx::test]
async fn p3_it_03_claim_overlap_names_conflicting_shift(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(40)).await;
    let mine = shift(&pool, w.published, w.station, Some(a), at(8, 14), at(8, 22)).await;
    let open = shift(&pool, w.published, w.station, None, at(8, 20), at(8, 23)).await;
    let err = ShiftClaimController::claim(&pool, a, open, now())
        .await
        .unwrap_err();
    assert_eq!(err.code.to_string(), "OVERLAP");
    let id = err.details.as_ref().unwrap()["conflictingShift"]["id"].as_i64();
    assert_eq!(id, Some(mine));
    assert_eq!(holder(&pool, open).await, None);
}

#[sqlx::test]
async fn p3_it_04_claim_back_to_back_is_not_an_overlap(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(40)).await;
    shift(&pool, w.published, w.station, Some(a), at(8, 14), at(8, 18)).await;
    let open = shift(&pool, w.published, w.station, None, at(8, 18), at(8, 22)).await; // starts exactly when mine ends
    ShiftClaimController::claim(&pool, a, open, now())
        .await
        .unwrap();
}

#[sqlx::test]
async fn p3_it_05_claim_over_cap_is_rejected(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(10)).await;
    shift(&pool, w.published, w.station, Some(a), at(8, 14), at(8, 22)).await; // 8 h
    let open = shift(&pool, w.published, w.station, None, at(9, 14), at(9, 18)).await; // +4 h = 12 > 10
    let err = ShiftClaimController::claim(&pool, a, open, now())
        .await
        .unwrap_err();
    assert_eq!(err.code.to_string(), "OVER_HOUR_CAP");
    assert_eq!(err.details.as_ref().unwrap()["capHours"].as_i64(), Some(10));
    assert_eq!(holder(&pool, open).await, None);
}

#[sqlx::test]
async fn p3_it_06_claim_exactly_at_cap_is_allowed(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(12)).await;
    shift(&pool, w.published, w.station, Some(a), at(8, 14), at(8, 22)).await; // 8 h
    let open = shift(&pool, w.published, w.station, None, at(9, 14), at(9, 18)).await; // +4 h = 12 = cap
    ShiftClaimController::claim(&pool, a, open, now())
        .await
        .unwrap();
}

#[sqlx::test]
async fn p3_it_07_claim_started_shift_is_rejected(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(40)).await;
    let open = shift(&pool, w.published, w.station, None, at(7, 10), at(7, 12)).await; // before now
    let err = ShiftClaimController::claim(&pool, a, open, now())
        .await
        .unwrap_err();
    assert_eq!(err.code.to_string(), "SHIFT_NOT_OPEN");
}

#[sqlx::test]
async fn p3_it_08_claim_in_draft_run_is_not_found(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(40)).await;
    let open = shift(&pool, w.draft, w.station, None, at(9, 14), at(9, 18)).await;
    let err = ShiftClaimController::claim(&pool, a, open, now())
        .await
        .unwrap_err();
    assert_eq!(err.code.to_string(), "NOT_FOUND");
}

#[sqlx::test]
async fn p3_it_09_open_shift_list_only_shows_published_future_open_shifts(pool: PgPool) {
    let w = world(&pool).await;
    let shown = shift(&pool, w.published, w.station, None, at(9, 14), at(9, 18)).await;
    shift(&pool, w.draft, w.station, None, at(9, 14), at(9, 18)).await; // draft: hidden
    shift(&pool, w.published, w.station, None, at(7, 10), at(7, 12)).await; // started: hidden
    let list = ShiftClaimController::open_shifts(&pool, now())
        .await
        .unwrap();
    assert_eq!(list.iter().map(|s| s.id).collect::<Vec<_>>(), vec![shown]);
}

#[sqlx::test]
async fn p3_it_10_my_schedule_is_own_published_next_14_days(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(40)).await;
    let b = worker(&pool, "Bea", Some(40)).await;
    let mine = shift(&pool, w.published, w.station, Some(a), at(8, 14), at(8, 22)).await;
    shift(&pool, w.draft, w.station, Some(a), at(9, 14), at(9, 22)).await; // draft: hidden
    shift(&pool, w.published, w.station, Some(b), at(8, 14), at(8, 22)).await; // someone else's
    shift(
        &pool,
        w.published,
        w.station,
        Some(a),
        at(30, 14),
        at(30, 22),
    )
    .await; // beyond 14 days
    let list = ShiftClaimController::my_schedule(&pool, a, now())
        .await
        .unwrap();
    assert_eq!(list.iter().map(|s| s.id).collect::<Vec<_>>(), vec![mine]);
    assert_eq!(list[0].date.to_string(), "2026-12-08");
}

#[sqlx::test]
async fn p3_it_11_home_summary(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(40)).await;
    shift(&pool, w.published, w.station, Some(a), at(8, 14), at(8, 22)).await; // 8 h this week
    shift(&pool, w.published, w.station, None, at(9, 14), at(9, 18)).await; // one open shift
    let h = ShiftClaimController::home(&pool, a, now()).await.unwrap();
    assert_eq!(h.week_scheduled_minutes, 480);
    assert_eq!(h.hour_cap, Some(40));
    assert_eq!(h.open_shift_count, 1);
    assert_eq!(h.next14_days.len(), 1);
    assert!(h.pending.swaps_incoming.is_empty() && h.pending.swaps_outgoing.is_empty());
}

// ------------------------------------------------------------------ availability (UC-13, FR-3.6)

fn window(weekday: i16, sh: u32, eh: u32, pref: &str) -> AvailabilityInput {
    AvailabilityInput {
        weekday,
        start_time: NaiveTime::from_hms_opt(sh, 0, 0).unwrap(),
        end_time: NaiveTime::from_hms_opt(eh, 0, 0).unwrap(),
        preference: pref.to_string(),
    }
}

#[sqlx::test]
async fn p3_it_12_availability_replace_replaces_everything(pool: PgPool) {
    let a = worker(&pool, "Ava", Some(40)).await;
    let saved = AvailabilityController::replace(
        &pool,
        a,
        vec![window(1, 9, 17, "preferred"), window(2, 9, 17, "available")],
    )
    .await
    .unwrap();
    assert_eq!(saved.len(), 2);
    let saved = AvailabilityController::replace(&pool, a, vec![window(3, 12, 20, "unavailable")])
        .await
        .unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(
        AvailabilityController::get(&pool, a).await.unwrap().len(),
        1
    );
}

#[sqlx::test]
async fn p3_it_13_availability_end_not_after_start_names_the_row_and_saves_nothing(pool: PgPool) {
    let a = worker(&pool, "Ava", Some(40)).await;
    AvailabilityController::replace(&pool, a, vec![window(1, 9, 17, "preferred")])
        .await
        .unwrap();
    let err = AvailabilityController::replace(
        &pool,
        a,
        vec![
            window(2, 9, 17, "available"),
            window(3, 10, 10, "available"),
        ],
    )
    .await
    .unwrap_err();
    assert_eq!(err.code.to_string(), "END_NOT_AFTER_START");
    assert_eq!(err.details.as_ref().unwrap()["index"].as_i64(), Some(1));
    assert_eq!(
        AvailabilityController::get(&pool, a).await.unwrap().len(),
        1
    ); // old data untouched
}

#[sqlx::test]
async fn p3_it_14_availability_rejects_bad_weekday_and_preference(pool: PgPool) {
    let a = worker(&pool, "Ava", Some(40)).await;
    let e1 = AvailabilityController::replace(&pool, a, vec![window(8, 9, 17, "available")])
        .await
        .unwrap_err();
    assert_eq!(e1.code.to_string(), "VALIDATION");
    let e2 = AvailabilityController::replace(&pool, a, vec![window(1, 9, 17, "maybe")])
        .await
        .unwrap_err();
    assert_eq!(e2.code.to_string(), "VALIDATION");
}

// ------------------------------------------------------------------ swaps: request (UC-08, FR-4.1)

#[sqlx::test]
async fn p3_it_15_swap_request_creates_pending_and_emails_counterpart(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let (view, fx) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    assert_eq!(view.state, "pending");
    assert_eq!(view.requester.worker_id, a);
    assert_eq!(view.counterpart.worker_id, b);
    assert_eq!(fx.emails.len(), 1);
    assert!(fx.emails[0].to.contains("bea"));
    assert_eq!(holder(&pool, sa).await, Some(a)); // nothing moves yet
}

#[sqlx::test]
async fn p3_it_16_swap_request_requires_holding_the_offered_shift(pool: PgPool) {
    let w = world(&pool).await;
    let (a, _b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let err = SwapController::request(&pool, a, sb, sa, now())
        .await
        .unwrap_err(); // offers B's shift
    assert_eq!(err.code.to_string(), "NOT_SHIFT_HOLDER");
}

#[sqlx::test]
async fn p3_it_17_swap_request_wanted_shift_must_belong_to_a_coworker(pool: PgPool) {
    let w = world(&pool).await;
    let (a, _b, sa, _sb) = pair(&pool, &w, 40, 40).await;
    let own2 = shift(
        &pool,
        w.published,
        w.station,
        Some(a),
        at(10, 14),
        at(10, 22),
    )
    .await;
    let open = shift(&pool, w.published, w.station, None, at(11, 14), at(11, 22)).await;
    assert_eq!(
        SwapController::request(&pool, a, sa, own2, now())
            .await
            .unwrap_err()
            .code
            .to_string(),
        "NOT_SHIFT_HOLDER"
    );
    assert_eq!(
        SwapController::request(&pool, a, sa, open, now())
            .await
            .unwrap_err()
            .code
            .to_string(),
        "NOT_SHIFT_HOLDER"
    );
}

#[sqlx::test]
async fn p3_it_18_swap_request_rejects_draft_shifts(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(40)).await;
    let b = worker(&pool, "Bea", Some(40)).await;
    let sa = shift(&pool, w.draft, w.station, Some(a), at(8, 14), at(8, 22)).await;
    let sb = shift(&pool, w.draft, w.station, Some(b), at(9, 14), at(9, 22)).await;
    let err = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap_err();
    assert_eq!(err.code.to_string(), "SHIFT_NOT_SWAPPABLE");
}

#[sqlx::test]
async fn p3_it_19_swap_request_rejects_started_shifts(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(40)).await;
    let b = worker(&pool, "Bea", Some(40)).await;
    let sa = shift(&pool, w.published, w.station, Some(a), at(7, 8), at(7, 12)).await; // started before now
    let sb = shift(&pool, w.published, w.station, Some(b), at(9, 14), at(9, 22)).await;
    let err = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap_err();
    assert_eq!(err.code.to_string(), "SHIFT_NOT_SWAPPABLE");
}

#[sqlx::test]
async fn p3_it_20_swap_candidates_list_only_coworker_published_future_shifts(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let own2 = shift(
        &pool,
        w.published,
        w.station,
        Some(a),
        at(10, 14),
        at(10, 22),
    )
    .await;
    let draft_b = shift(&pool, w.draft, w.station, Some(b), at(10, 14), at(10, 22)).await;
    let list = SwapController::candidates(&pool, a, sa, now())
        .await
        .unwrap();
    let ids: Vec<i64> = list.iter().map(|c| c.shift_id).collect();
    assert!(ids.contains(&sb));
    assert!(!ids.contains(&sa) && !ids.contains(&own2) && !ids.contains(&draft_b));
    let err = SwapController::candidates(&pool, a, sb, now())
        .await
        .unwrap_err(); // not A's shift
    assert_eq!(err.code.to_string(), "NOT_SHIFT_HOLDER");
}

// ------------------------------------------------------------------ swaps: respond (UC-09, FR-4.2, FR-4.4)

#[sqlx::test]
async fn p3_it_21_accept_moves_swap_to_supervisor_queue(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    let (view, fx) = SwapController::accept(&pool, b, req.id, now())
        .await
        .unwrap();
    assert_eq!(view.state, "accepted");
    assert!(fx.emails.iter().any(|e| e.to.contains("ava"))); // requester told
    let queue = SwapController::queue(&pool).await.unwrap();
    assert_eq!(queue.iter().map(|s| s.id).collect::<Vec<_>>(), vec![req.id]);
}

#[sqlx::test]
async fn p3_it_22_only_the_counterpart_can_accept_or_decline(pool: PgPool) {
    let w = world(&pool).await;
    let (a, _b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    assert_eq!(
        SwapController::accept(&pool, a, req.id, now())
            .await
            .unwrap_err()
            .code
            .to_string(),
        "NOT_A_PARTY"
    );
    assert_eq!(
        SwapController::decline(&pool, a, req.id, now())
            .await
            .unwrap_err()
            .code
            .to_string(),
        "NOT_A_PARTY"
    );
}

#[sqlx::test]
async fn p3_it_23_accept_twice_is_a_state_conflict(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    SwapController::accept(&pool, b, req.id, now())
        .await
        .unwrap();
    assert_eq!(
        SwapController::accept(&pool, b, req.id, now())
            .await
            .unwrap_err()
            .code
            .to_string(),
        "STATE_CONFLICT"
    );
}

#[sqlx::test]
async fn p3_it_24_decline_leaves_both_shifts_unchanged(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    let (view, fx) = SwapController::decline(&pool, b, req.id, now())
        .await
        .unwrap();
    assert_eq!(view.state, "declined");
    assert!(fx.emails.iter().any(|e| e.to.contains("ava")));
    assert_eq!(
        (holder(&pool, sa).await, holder(&pool, sb).await),
        (Some(a), Some(b))
    );
}

#[sqlx::test]
async fn p3_it_25_cancel_rules(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    // counterpart may not cancel while still pending (they should decline)
    let (r1, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    assert_eq!(
        SwapController::cancel(&pool, b, r1.id, now())
            .await
            .unwrap_err()
            .code
            .to_string(),
        "STATE_CONFLICT"
    );
    // requester cancels while pending
    assert_eq!(
        SwapController::cancel(&pool, a, r1.id, now())
            .await
            .unwrap()
            .0
            .state,
        "canceled"
    );
    // counterpart may cancel after accepting
    let (r2, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    SwapController::accept(&pool, b, r2.id, now())
        .await
        .unwrap();
    assert_eq!(
        SwapController::cancel(&pool, b, r2.id, now())
            .await
            .unwrap()
            .0
            .state,
        "canceled"
    );
    // a finished request cannot be canceled again
    assert_eq!(
        SwapController::cancel(&pool, a, r2.id, now())
            .await
            .unwrap_err()
            .code
            .to_string(),
        "STATE_CONFLICT"
    );
}

// ------------------------------------------------------------------ swaps: approve (UC-10, FR-4.3, NFR-3.2)

#[sqlx::test]
async fn p3_it_26_full_flow_request_accept_approve_swaps_both_shifts(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    SwapController::accept(&pool, b, req.id, now())
        .await
        .unwrap();
    let (view, fx) = SwapController::approve(&pool, w.supervisor_user, req.id, now())
        .await
        .unwrap();
    assert_eq!(view.state, "approved");
    assert_eq!(
        (holder(&pool, sa).await, holder(&pool, sb).await),
        (Some(b), Some(a))
    );
    assert_eq!(fx.emails.len(), 2); // both workers told
}

#[sqlx::test]
async fn p3_it_27_approve_requires_an_accepted_swap(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap(); // still pending
    let err = SwapController::approve(&pool, w.supervisor_user, req.id, now())
        .await
        .unwrap_err();
    assert_eq!(err.code.to_string(), "STATE_CONFLICT");
    assert_eq!(
        (holder(&pool, sa).await, holder(&pool, sb).await),
        (Some(a), Some(b))
    );
}

#[sqlx::test]
async fn p3_it_28_approve_over_cap_ends_as_denied_and_nothing_moves(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(8)).await; // cap 8 h
    let b = worker(&pool, "Bea", Some(40)).await;
    let sa = shift(&pool, w.published, w.station, Some(a), at(8, 14), at(8, 22)).await; // 8 h
    let sb = shift(&pool, w.published, w.station, Some(b), at(9, 10), at(9, 20)).await; // 10 h > Ava's cap
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    SwapController::accept(&pool, b, req.id, now())
        .await
        .unwrap();
    let (view, fx) = SwapController::approve(&pool, w.supervisor_user, req.id, now())
        .await
        .unwrap();
    assert_eq!(view.state, "denied");
    assert!(view.deny_reason.unwrap().contains("weekly hour cap"));
    assert_eq!(
        (holder(&pool, sa).await, holder(&pool, sb).await),
        (Some(a), Some(b))
    );
    assert_eq!(fx.emails.len(), 2);
}

#[sqlx::test]
async fn p3_it_29_approve_exactly_at_cap_is_allowed(pool: PgPool) {
    let w = world(&pool).await;
    let a = worker(&pool, "Ava", Some(10)).await; // cap 10 h
    let b = worker(&pool, "Bea", Some(40)).await;
    let sa = shift(&pool, w.published, w.station, Some(a), at(8, 14), at(8, 22)).await; // 8 h, leaves
    let sb = shift(&pool, w.published, w.station, Some(b), at(9, 10), at(9, 20)).await; // 10 h = cap
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    SwapController::accept(&pool, b, req.id, now())
        .await
        .unwrap();
    let (view, _) = SwapController::approve(&pool, w.supervisor_user, req.id, now())
        .await
        .unwrap();
    assert_eq!(view.state, "approved");
}

#[sqlx::test]
async fn p3_it_30_approve_with_overlap_ends_as_denied(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    shift(&pool, w.published, w.station, Some(a), at(9, 12), at(9, 16)).await; // Ava's other shift overlaps sb (Wed 14-22)
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    SwapController::accept(&pool, b, req.id, now())
        .await
        .unwrap();
    let (view, _) = SwapController::approve(&pool, w.supervisor_user, req.id, now())
        .await
        .unwrap();
    assert_eq!(view.state, "denied");
    assert!(view.deny_reason.unwrap().contains("overlapping"));
    assert_eq!(
        (holder(&pool, sa).await, holder(&pool, sb).await),
        (Some(a), Some(b))
    );
}

#[sqlx::test]
async fn p3_it_31_deny_keeps_both_shifts(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    SwapController::accept(&pool, b, req.id, now())
        .await
        .unwrap();
    let (view, fx) = SwapController::deny(&pool, w.supervisor_user, req.id, now())
        .await
        .unwrap();
    assert_eq!(view.state, "denied");
    assert_eq!(fx.emails.len(), 2);
    assert_eq!(
        (holder(&pool, sa).await, holder(&pool, sb).await),
        (Some(a), Some(b))
    );
}

// ------------------------------------------------------------------ swaps: stale (FR-4.5)

#[sqlx::test]
async fn p3_it_32_approving_one_swap_marks_other_open_requests_on_those_shifts_stale(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let c = worker(&pool, "Cy", Some(40)).await;
    let sc = shift(
        &pool,
        w.published,
        w.station,
        Some(c),
        at(10, 14),
        at(10, 22),
    )
    .await;
    let (first, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    let (second, _) = SwapController::request(&pool, c, sc, sa, now())
        .await
        .unwrap(); // Cy also wants Ava's shift
    SwapController::accept(&pool, b, first.id, now())
        .await
        .unwrap();
    let (_, fx) = SwapController::approve(&pool, w.supervisor_user, first.id, now())
        .await
        .unwrap();
    assert_eq!(swap_state(&pool, second.id).await, "stale");
    assert_eq!(swap_state(&pool, first.id).await, "approved");
    assert_eq!(fx.emails.len(), 4); // 2 for the approval + 2 for the stale request
}

#[sqlx::test]
async fn p3_it_33_approve_marks_swap_stale_if_a_shift_changed_hands(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let c = worker(&pool, "Cy", Some(40)).await;
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    SwapController::accept(&pool, b, req.id, now())
        .await
        .unwrap();
    sqlx::query("UPDATE scheduled_shifts SET worker_id = $1 WHERE id = $2")
        .bind(c)
        .bind(sa)
        .execute(&pool)
        .await
        .unwrap(); // e.g. changed by time off
    let (view, _) = SwapController::approve(&pool, w.supervisor_user, req.id, now())
        .await
        .unwrap();
    assert_eq!(view.state, "stale");
    assert_eq!(
        (holder(&pool, sa).await, holder(&pool, sb).await),
        (Some(c), Some(b))
    ); // approval did not move anything
}

#[sqlx::test]
async fn p3_it_34_mark_stale_for_shifts_returns_ids_and_ignores_decided_swaps(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let (open, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    let (done, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    SwapController::decline(&pool, b, done.id, now())
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let ids = SwapController::mark_stale_for_shifts(&mut conn, &[sa])
        .await
        .unwrap();
    assert_eq!(ids, vec![open.id]);
    assert_eq!(swap_state(&pool, done.id).await, "declined");
}

#[sqlx::test]
async fn p3_it_35_workers_list_shows_outgoing_and_incoming(pool: PgPool) {
    let w = world(&pool).await;
    let (a, b, sa, sb) = pair(&pool, &w, 40, 40).await;
    let (req, _) = SwapController::request(&pool, a, sa, sb, now())
        .await
        .unwrap();
    let (a_out, a_in) = SwapController::list_for_worker(&pool, a).await.unwrap();
    let (b_out, b_in) = SwapController::list_for_worker(&pool, b).await.unwrap();
    assert_eq!(
        (a_out.len(), a_in.len(), b_out.len(), b_in.len()),
        (1, 0, 0, 1)
    );
    assert_eq!(b_in[0].id, req.id);
}
