//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! `TimesheetController` «control»: View Timesheet (UC-21, FR-6.3) and Export
//! Timesheets to CSV (UC-20, FR-6.4, IR-3.2).

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::Serialize;
use sqlx::PgPool;

use crate::{
    entity::{timesheet::TimesheetRow, worker::Worker},
    error::{AppError, AppResult},
};

/// Longest range one request may cover, in days.
pub const MAX_RANGE_DAYS: i64 = 366;

/// `GET /api/timesheets` response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timesheet {
    pub worker: TimesheetWorker,
    pub shifts: Vec<TimesheetShift>,
    /// Minutes of the closed shifts in the range.
    pub total_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimesheetWorker {
    pub id: i64,
    pub first_name: String,
    pub last_name: String,
    pub badge_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimesheetShift {
    pub id: i64,
    /// Local date of the clock-in.
    pub date: NaiveDate,
    pub station_name: String,
    pub clock_in: DateTime<Utc>,
    pub clock_out: Option<DateTime<Utc>>,
    pub duration_minutes: Option<i64>,
    pub flags: Vec<&'static str>,
}

/// The CSV header row (FR-6.4: worker name and badge ID included).
pub const CSV_HEADER: &str = "worker_name,badge_id,date,station,clock_in,clock_out,duration,flags";

/// `TimesheetController` «control». Stateless.
pub struct TimesheetController;

impl TimesheetController {
    /// FR-6.3: one worker's shifts with clock-in, clock-out, duration and flags.
    pub async fn get_timesheet(
        db: &PgPool,
        worker_id: i64,
        from: NaiveDate,
        to: NaiveDate,
        tz: Tz,
    ) -> AppResult<Timesheet> {
        check_range(from, to)?;
        let worker = Worker::find_by_id(db, worker_id)
            .await?
            .ok_or_else(|| AppError::not_found("NOT_FOUND", "Worker not found."))?;
        let rows = TimesheetRow::list(db, Some(&[worker_id]), from, to, tz).await?;
        let total_minutes = rows.iter().filter_map(TimesheetRow::duration_minutes).sum();
        let shifts = rows
            .iter()
            .map(|r| TimesheetShift {
                id: r.shift_id,
                date: r.clock_in.with_timezone(&tz).date_naive(),
                station_name: r.station_name.clone(),
                clock_in: r.clock_in,
                clock_out: r.clock_out,
                duration_minutes: r.duration_minutes(),
                flags: r.flags(),
            })
            .collect();
        Ok(Timesheet {
            worker: TimesheetWorker {
                id: worker.id,
                first_name: worker.first_name,
                last_name: worker.last_name,
                badge_id: worker.badge_id,
            },
            shifts,
            total_minutes,
        })
    }

    /// FR-6.4: every **closed** shift in the range as CSV, for the given workers
    /// (all when `None`). Times are local (ORG_TZ), duration is `h:mm`.
    pub async fn export_csv(
        db: &PgPool,
        worker_ids: Option<&[i64]>,
        from: NaiveDate,
        to: NaiveDate,
        tz: Tz,
    ) -> AppResult<String> {
        check_range(from, to)?;
        let rows = TimesheetRow::list(db, worker_ids, from, to, tz).await?;
        let mut csv = String::from(CSV_HEADER);
        csv.push_str("\r\n");
        for r in rows.iter().filter(|r| r.clock_out.is_some()) {
            let clock_in = r.clock_in.with_timezone(&tz);
            let clock_out = r.clock_out.map(|o| o.with_timezone(&tz));
            let fields = [
                format!("{} {}", r.first_name, r.last_name),
                r.badge_id.clone(),
                clock_in.format("%Y-%m-%d").to_string(),
                r.station_name.clone(),
                clock_in.format("%Y-%m-%d %H:%M").to_string(),
                clock_out
                    .map(|o| o.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default(),
                r.duration_minutes().map(hours_minutes).unwrap_or_default(),
                r.flags().join(";"),
            ];
            let line: Vec<String> = fields.iter().map(|f| csv_field(f)).collect();
            csv.push_str(&line.join(","));
            csv.push_str("\r\n");
        }
        Ok(csv)
    }
}

/// 422 END_BEFORE_START when `to` is before `from`; 422 VALIDATION for over a year.
fn check_range(from: NaiveDate, to: NaiveDate) -> AppResult<()> {
    if to < from {
        return Err(AppError::unprocessable(
            "END_BEFORE_START",
            "The end date is before the start date.",
        ));
    }
    if (to - from).num_days() > MAX_RANGE_DAYS {
        return Err(AppError::unprocessable(
            "VALIDATION",
            "Choose a range of at most one year.",
        ));
    }
    Ok(())
}

/// 474 → "7:54".
pub fn hours_minutes(minutes: i64) -> String {
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

/// RFC 4180 quoting: wrap in quotes when the field holds a comma, quote or
/// line break, and double any quote inside. A leading `=`, `+`, `-` or `@` is
/// prefixed with `'` so spreadsheets do not run it as a formula.
pub fn csv_field(value: &str) -> String {
    let value = if value.starts_with(['=', '+', '-', '@']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_and_minutes() {
        assert_eq!(hours_minutes(474), "7:54");
        assert_eq!(hours_minutes(480), "8:00");
        assert_eq!(hours_minutes(5), "0:05");
    }

    #[test]
    fn csv_fields_are_quoted_when_needed() {
        assert_eq!(csv_field("Packing"), "Packing");
        assert_eq!(csv_field("Lopez, Ana"), "\"Lopez, Ana\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("=SUM(A1)"), "'=SUM(A1)");
    }

    #[test]
    fn range_rules() {
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert!(check_range(d("2026-12-07"), d("2026-12-07")).is_ok());
        assert_eq!(
            check_range(d("2026-12-08"), d("2026-12-07"))
                .unwrap_err()
                .code,
            "END_BEFORE_START"
        );
        assert_eq!(
            check_range(d("2025-01-01"), d("2026-12-07"))
                .unwrap_err()
                .code,
            "VALIDATION"
        );
    }
}
