//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! `ScheduleController` «control»: Generate Schedule (UC-17), Adjust Schedule
//! (UC-18) and Publish Schedule (UC-19). It loads the inputs, calls the pure
//! [`generator::generate`], and stores the result; every change runs in one
//! transaction (NFR-3.2). Emails and realtime events are sent by the HTTP
//! handler after the commit, from what these methods return.

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Serialize;
use serde_json::json;
use sqlx::{PgConnection, PgPool};

use crate::{
    control::{
        auth_controller::hash_token,
        generator::{self, coverage_pct, Input, Preference, SlotInput, Span, Window, WorkerInput},
    },
    entity::{
        demand_template::DemandTemplate,
        schedule_run::ScheduleRun,
        scheduled_shift::{RunWorker, ScheduledShift, ShiftHolder},
    },
    error::{AppError, AppResult},
};

/// `GET /api/schedule/runs/:id` and the result of every change.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RunView {
    pub run: ScheduleRun,
    pub shifts: Vec<ScheduledShift>,
    pub workers: Vec<RunWorker>,
}

/// `ScheduleController` «control». Stateless; every method takes its inputs.
pub struct ScheduleController;

impl ScheduleController {
    /// UC-17, FR-5.3: generates the draft for `week_start` from a template,
    /// replacing an existing draft of that week.
    ///
    /// 422 `INVALID_WEEK` (not a Monday, or outside the template's dates);
    /// 409 `WEEK_ALREADY_PUBLISHED`; 422 `MISSING_INPUTS` with `details.missing`.
    pub async fn generate_draft(
        db: &PgPool,
        template_id: i64,
        week_start: NaiveDate,
        by_user_id: i64,
        tz: Tz,
    ) -> AppResult<RunView> {
        let mut tx = db.begin().await?;
        let template = DemandTemplate::find(&mut *tx, template_id)
            .await?
            .ok_or_else(|| AppError::not_found("NOT_FOUND", "Template not found."))?;
        if !template.covers(week_start) {
            return Err(AppError::unprocessable(
                "INVALID_WEEK",
                "Choose a Monday inside the template's effective dates.",
            )
            .with_details(json!({
                "effectiveFrom": template.effective_from,
                "effectiveTo": template.effective_to,
            })));
        }
        if ScheduleRun::week_is_published(&mut tx, week_start).await? {
            return Err(AppError::conflict(
                "WEEK_ALREADY_PUBLISHED",
                "This week already has a published schedule.",
            ));
        }
        let input = load_input(&mut tx, template_id, week_start, tz).await?;
        let output = generator::generate(&input).map_err(|e| {
            AppError::unprocessable(
                "MISSING_INPUTS",
                "Some active workers are missing availability or an hour cap.",
            )
            .with_details(json!({ "missing": e.missing }))
        })?;

        ScheduleRun::delete_draft(&mut tx, week_start).await?;
        let run = ScheduleRun::insert_draft(
            &mut tx,
            template_id,
            week_start,
            &inputs_hash(template_id, week_start, &input),
            output.coverage_pct(),
            output.unfilled_count() as i32,
            by_user_id,
        )
        .await?;
        for a in &output.assignments {
            ScheduledShift::insert(
                &mut tx,
                run.id,
                a.slot_id,
                a.station_id,
                a.worker_id,
                a.starts_at,
                a.ends_at,
            )
            .await?;
        }
        tx.commit().await?;
        Self::view(db, run.id).await
    }

    /// UC-18, FR-5.4: moves a draft shift to a worker (`Some`) or to Unfilled (`None`).
    ///
    /// 404 unknown run, shift or worker; 409 `RUN_LOCKED` (published),
    /// `OVERLAP`, `OVER_HOUR_CAP`.
    pub async fn reassign(
        db: &PgPool,
        run_id: i64,
        shift_id: i64,
        worker_id: Option<i64>,
        now: DateTime<Utc>,
    ) -> AppResult<RunView> {
        let mut tx = db.begin().await?;
        let run = ScheduleRun::find_for_update(&mut tx, run_id)
            .await?
            .ok_or_else(|| AppError::not_found("NOT_FOUND", "Schedule not found."))?;
        if !run.is_draft() {
            return Err(AppError::conflict(
                "RUN_LOCKED",
                "A published schedule cannot be changed here.",
            ));
        }
        let shift = ScheduledShift::find_in_run_for_update(&mut tx, run_id, shift_id)
            .await?
            .ok_or_else(|| AppError::not_found("NOT_FOUND", "Shift not found."))?;
        if let Some(wid) = worker_id {
            check_can_hold(&mut tx, run_id, &shift, wid).await?;
        }
        ScheduledShift::set_worker(&mut tx, shift_id, worker_id, now).await?;
        let shifts = ScheduledShift::for_run(&mut *tx, run_id).await?;
        let (pct, unfilled) = coverage_of(&shifts);
        ScheduleRun::set_coverage(&mut tx, run_id, pct, unfilled).await?;
        tx.commit().await?;
        Self::view(db, run_id).await
    }

    /// UC-19, FR-5.5: publishes a draft. Returns the view and the shift
    /// holders the handler emails after the commit.
    ///
    /// 404 unknown run; 409 `RUN_LOCKED` (already published),
    /// `WEEK_ALREADY_PUBLISHED`.
    pub async fn publish(
        db: &PgPool,
        run_id: i64,
        now: DateTime<Utc>,
    ) -> AppResult<(RunView, Vec<ShiftHolder>)> {
        let mut tx = db.begin().await?;
        let run = ScheduleRun::find_for_update(&mut tx, run_id)
            .await?
            .ok_or_else(|| AppError::not_found("NOT_FOUND", "Schedule not found."))?;
        if !run.is_draft() {
            return Err(AppError::conflict(
                "RUN_LOCKED",
                "This schedule is already published.",
            ));
        }
        if ScheduleRun::week_is_published(&mut tx, run.week_start).await? {
            return Err(AppError::conflict(
                "WEEK_ALREADY_PUBLISHED",
                "This week already has a published schedule.",
            ));
        }
        ScheduleRun::publish(&mut tx, run_id, now).await?;
        let holders = ScheduledShift::holders(&mut *tx, run_id).await?;
        tx.commit().await?;
        Ok((Self::view(db, run_id).await?, holders))
    }

    /// The run with its shifts and every active worker's minutes in it.
    pub async fn view(db: &PgPool, run_id: i64) -> AppResult<RunView> {
        let run = ScheduleRun::find(db, run_id)
            .await?
            .ok_or_else(|| AppError::not_found("NOT_FOUND", "Schedule not found."))?;
        Ok(RunView {
            shifts: ScheduledShift::for_run(db, run_id).await?,
            workers: ScheduledShift::run_workers(db, run_id).await?,
            run,
        })
    }
}

/// FR-5.4: a worker may take a draft shift when they are active, it overlaps
/// none of their shifts in this run, and it keeps them within their cap.
async fn check_can_hold(
    tx: &mut PgConnection,
    run_id: i64,
    shift: &ScheduledShift,
    worker_id: i64,
) -> AppResult<()> {
    let row: Option<(String, Option<i32>)> = sqlx::query_as(
        "SELECT first_name || ' ' || last_name, weekly_hour_cap FROM workers WHERE id = $1 AND active",
    )
    .bind(worker_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((name, cap)) = row else {
        return Err(AppError::not_found("NOT_FOUND", "Worker not found."));
    };
    let others: Vec<ScheduledShift> = ScheduledShift::for_run(&mut *tx, run_id)
        .await?
        .into_iter()
        .filter(|s| s.worker_id == Some(worker_id) && s.id != shift.id)
        .collect();
    let this = Span::new(shift.starts_at, shift.ends_at);
    if others
        .iter()
        .any(|s| Span::new(s.starts_at, s.ends_at).overlaps(&this))
    {
        return Err(AppError::conflict(
            "OVERLAP",
            format!("{name} already has a shift at that time."),
        ));
    }
    let scheduled: i64 = others.iter().map(ScheduledShift::minutes).sum();
    let cap_minutes = i64::from(cap.unwrap_or(0)) * 60;
    if scheduled + shift.minutes() > cap_minutes {
        return Err(AppError::conflict(
            "OVER_HOUR_CAP",
            format!(
                "This shift would put {name} over their weekly hour cap of {} h.",
                cap.unwrap_or(0)
            ),
        )
        .with_details(json!({
            "capHours": cap.unwrap_or(0),
            "scheduledHours": scheduled as f64 / 60.0,
            "shiftHours": shift.minutes() as f64 / 60.0,
        })));
    }
    Ok(())
}

/// Coverage and unfilled count of a run's shifts.
fn coverage_of(shifts: &[ScheduledShift]) -> (f64, i32) {
    let pct = coverage_pct(
        shifts
            .iter()
            .map(|s| (Span::new(s.starts_at, s.ends_at), s.worker_id.is_some())),
    );
    let unfilled = shifts.iter().filter(|s| s.worker_id.is_none()).count() as i32;
    (pct, unfilled)
}

/// Local date + local time in `tz` → UTC (the earliest instant if ambiguous).
fn instant(tz: Tz, date: NaiveDate, time: NaiveTime) -> DateTime<Utc> {
    let local = date.and_time(time);
    tz.from_local_datetime(&local)
        .earliest()
        .unwrap_or_else(|| tz.from_utc_datetime(&local))
        .with_timezone(&Utc)
}

/// The date of an ISO weekday (1 = Monday) in the week starting `week_start`.
fn day_of(week_start: NaiveDate, weekday: i16) -> NaiveDate {
    week_start + Duration::days(i64::from(weekday) - 1)
}

/// Loads the slots and every active worker's availability, cap, approved time
/// off and other published shifts that week, as UTC spans.
async fn load_input(
    tx: &mut PgConnection,
    template_id: i64,
    week_start: NaiveDate,
    tz: Tz,
) -> AppResult<Input> {
    let week_from = instant(tz, week_start, NaiveTime::MIN);
    let week_to = instant(tz, week_start + Duration::days(7), NaiveTime::MIN);

    let slots = DemandTemplate::slots(&mut *tx, template_id)
        .await?
        .into_iter()
        .map(|s| {
            let date = day_of(week_start, s.weekday);
            SlotInput {
                slot_id: s.id,
                station_id: s.station_id,
                station_code: s.station_code,
                span: Span::new(
                    instant(tz, date, s.start_time),
                    instant(tz, date, s.end_time),
                ),
                head_count: s.head_count,
            }
        })
        .collect();

    let workers: Vec<(i64, String, Option<i32>)> = sqlx::query_as(
        "SELECT id, first_name || ' ' || last_name, weekly_hour_cap
           FROM workers WHERE active ORDER BY id",
    )
    .fetch_all(&mut *tx)
    .await?;
    let availability: Vec<(i64, i16, NaiveTime, NaiveTime, String)> = sqlx::query_as(
        "SELECT a.worker_id, a.weekday, a.start_time, a.end_time, a.preference
           FROM availability a JOIN workers w ON w.id = a.worker_id
          WHERE w.active",
    )
    .fetch_all(&mut *tx)
    .await?;
    let time_off: Vec<(i64, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT worker_id, start_date, end_date FROM time_off_requests
          WHERE state = 'approved' AND start_date < $2 AND end_date >= $1",
    )
    .bind(week_start)
    .bind(week_start + Duration::days(7))
    .fetch_all(&mut *tx)
    .await?;

    let mut out = Vec::with_capacity(workers.len());
    for (id, name, hour_cap) in workers {
        let rows: Vec<_> = availability.iter().filter(|a| a.0 == id).collect();
        let windows = rows
            .iter()
            .map(|(_, weekday, start, end, pref)| {
                let date = day_of(week_start, *weekday);
                Window {
                    span: Span::new(instant(tz, date, *start), instant(tz, date, *end)),
                    preference: match pref.as_str() {
                        "preferred" => Preference::Preferred,
                        "available" => Preference::Available,
                        _ => Preference::Unavailable,
                    },
                }
            })
            .collect();
        let off = time_off
            .iter()
            .filter(|t| t.0 == id)
            .map(|(_, from, to)| {
                Span::new(
                    instant(tz, *from, NaiveTime::MIN),
                    instant(tz, *to + Duration::days(1), NaiveTime::MIN),
                )
            })
            .collect();
        let busy = ScheduledShift::published_for_worker_between(&mut *tx, id, week_from, week_to)
            .await?
            .into_iter()
            .map(|s| Span::new(s.starts_at, s.ends_at))
            .collect();
        out.push(WorkerInput {
            id,
            name,
            hour_cap,
            has_availability: !rows.is_empty(),
            windows,
            time_off: off,
            busy,
        });
    }
    Ok(Input {
        slots,
        workers: out,
    })
}

/// A fingerprint of the inputs, stored on the run (`schedule_runs.inputs_hash`).
fn inputs_hash(template_id: i64, week_start: NaiveDate, input: &Input) -> String {
    hash_token(&format!("{template_id}|{week_start}|{input:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_times_become_utc_in_the_org_time_zone() {
        let tz: Tz = "America/Detroit".parse().unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let t = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        assert_eq!(instant(tz, d, t).to_rfc3339(), "2026-12-07T14:00:00+00:00");
        assert_eq!(day_of(d, 7), NaiveDate::from_ymd_opt(2026, 12, 13).unwrap());
    }
}
