//! Author: Yaseen (P3 Worker self-service & swaps)
//!
//! P3 glue. This is the file in P3's Rust code that touches other parts' types (`AppError`,
//! `AppState`, the mailer, the realtime hub) and re-implements two shared rules (overlap,
//! weekly minutes) until Jimmie's versions are merged. The signatures used here were checked
//! against Alp's merged skeleton (error.rs, state.rs, email_notifier.rs, realtime.rs).
//!
//! Controllers never send email or publish events themselves: they return an [`Effects`]
//! value and the HTTP handler calls [`apply`] AFTER the transaction has committed
//! (architecture doc §6: "publish is called after the transaction commits").

use axum::http::StatusCode;
use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use serde_json::Value;
use sqlx::PgConnection;

use crate::error::AppError;
use crate::state::AppState;

// ---------------------------------------------------------------- errors (doc §4)
// Thin wrappers over Alp's `AppError` constructors (`crate::error`). `AppError.code` is a
// `&'static str`, so every code below is a string literal.

/// Any status with a stable code, a user-facing message and optional `details`.
pub fn make(
    status: StatusCode,
    code: &'static str,
    message: impl Into<String>,
    details: Option<Value>,
) -> AppError {
    let mut e = AppError::new(status, code, message);
    e.details = details;
    e
}

pub fn not_found(message: &str) -> AppError {
    AppError::not_found("NOT_FOUND", message)
}
pub fn forbidden(code: &'static str, message: &str) -> AppError {
    AppError::forbidden(code, message)
}
pub fn not_linked() -> AppError {
    AppError::forbidden(
        "NOT_LINKED",
        crate::boundary::http::extract::NOT_LINKED_MESSAGE,
    )
}
pub fn bad_request(message: &str) -> AppError {
    AppError::bad_request(message)
}
pub fn conflict(
    code: &'static str,
    message: impl Into<String>,
    details: Option<Value>,
) -> AppError {
    make(StatusCode::CONFLICT, code, message, details)
}
pub fn unprocessable(
    code: &'static str,
    message: impl Into<String>,
    details: Option<Value>,
) -> AppError {
    make(StatusCode::UNPROCESSABLE_ENTITY, code, message, details)
}

/// Database errors are logged and returned as a generic 500 (`From<sqlx::Error>` in `error.rs`).
pub fn db_err(e: sqlx::Error) -> AppError {
    AppError::from(e)
}

// ---------------------------------------------------------------- time (ORG_TZ, A6)

/// Organization time zone (`ORG_TZ`, default America/Detroit).
pub fn org_tz() -> Tz {
    std::env::var("ORG_TZ")
        .ok()
        .and_then(|s| s.parse::<Tz>().ok())
        .unwrap_or(chrono_tz::America::Detroit)
}

/// Monday of the week containing `d` (A6: a week runs Monday to Sunday).
pub fn week_start_of(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

/// Monday (local date) of the week in which instant `t` falls.
pub fn week_start_for_instant(t: DateTime<Utc>, tz: Tz) -> NaiveDate {
    week_start_of(t.with_timezone(&tz).date_naive())
}

/// Local midnight of `date`, as a UTC instant.
pub fn local_midnight_utc(date: NaiveDate, tz: Tz) -> DateTime<Utc> {
    let naive = date.and_hms_opt(0, 0, 0).expect("midnight exists");
    tz.from_local_datetime(&naive)
        .earliest()
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&naive))
}

/// "Tue Dec 8, 9:00 AM–5:00 PM" in local time, for user-facing messages.
pub fn fmt_range_local(start: DateTime<Utc>, end: DateTime<Utc>, tz: Tz) -> String {
    format!(
        "{}–{}",
        start.with_timezone(&tz).format("%a %b %-d, %-I:%M %p"),
        end.with_timezone(&tz).format("%-I:%M %p")
    )
}

// ---------------------------------------------------------------- shared rules (doc §8)
// Doc §8 gives P2 ownership of `ScheduledShift::find_overlap` and
// `ScheduledShift::scheduled_minutes_in_week`. Until Jimmie's real bodies are merged these two
// adapters implement the same rule with plain SQL so P3 compiles and its tests run alone.
// When P2's functions are merged, replace the BODIES below with calls to them (same inputs).

/// A shift that overlaps the one being checked.
#[derive(Debug, Clone)]
pub struct ConflictShift {
    pub id: i64,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

/// First of the worker's shifts (not in `exclude_ids`) that overlaps [starts_at, ends_at).
pub async fn find_overlap(
    conn: &mut PgConnection,
    worker_id: i64,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    exclude_ids: &[i64],
) -> Result<Option<ConflictShift>, AppError> {
    let row: Option<(i64, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, starts_at, ends_at FROM scheduled_shifts \
         WHERE worker_id = $1 AND state NOT IN ('superseded','canceled') \
           AND starts_at < $3 AND ends_at > $2 AND NOT (id = ANY($4)) \
         ORDER BY starts_at LIMIT 1",
    )
    .bind(worker_id)
    .bind(starts_at)
    .bind(ends_at)
    .bind(exclude_ids)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?;
    Ok(row.map(|(id, starts_at, ends_at)| ConflictShift {
        id,
        starts_at,
        ends_at,
    }))
}

/// Minutes the worker is scheduled in the Monday-Sunday week starting `week_start` (local date),
/// not counting `exclude_ids`.
pub async fn scheduled_minutes_in_week(
    conn: &mut PgConnection,
    worker_id: i64,
    week_start: NaiveDate,
    exclude_ids: &[i64],
) -> Result<i64, AppError> {
    let tz = org_tz();
    let from = local_midnight_utc(week_start, tz);
    let to = local_midnight_utc(week_start + Duration::days(7), tz);
    let (mins,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(EXTRACT(EPOCH FROM (ends_at - starts_at))) / 60, 0)::BIGINT \
         FROM scheduled_shifts \
         WHERE worker_id = $1 AND state NOT IN ('superseded','canceled') \
           AND starts_at >= $2 AND starts_at < $3 AND NOT (id = ANY($4))",
    )
    .bind(worker_id)
    .bind(from)
    .bind(to)
    .bind(exclude_ids)
    .fetch_one(&mut *conn)
    .await
    .map_err(db_err)?;
    Ok(mins)
}

// ---------------------------------------------------------------- side effects

/// Realtime rooms P3 publishes to (doc §6).
#[derive(Debug, Clone)]
pub enum RoomKey {
    Schedule,
    User(i64),
    RoleSupervisor,
}

#[derive(Debug, Clone)]
pub struct OutEvent {
    pub room: RoomKey,
    pub kind: &'static str,
    pub data: Value,
}

#[derive(Debug, Clone)]
pub struct OutEmail {
    pub to: String,
    pub subject: String,
    pub body: String,
}

/// Emails and realtime events a controller wants sent once its transaction has committed.
#[derive(Debug, Default, Clone)]
pub struct Effects {
    pub emails: Vec<OutEmail>,
    pub events: Vec<OutEvent>,
}

impl Effects {
    pub fn email(
        &mut self,
        to: impl Into<String>,
        subject: impl Into<String>,
        body: impl Into<String>,
    ) {
        self.emails.push(OutEmail {
            to: to.into(),
            subject: subject.into(),
            body: body.into(),
        });
    }
    pub fn event(&mut self, room: RoomKey, kind: &'static str, data: Value) {
        self.events.push(OutEvent { room, kind, data });
    }
    pub fn merge(&mut self, other: Effects) {
        self.emails.extend(other.emails);
        self.events.extend(other.events);
    }
}

/// Sends the emails and publishes the events. Call AFTER the transaction has committed.
///
/// `state.mailer.send(Email { to, subject, body })` and `state.hub.publish(Room, Event)` are
/// synchronous, non-blocking and never fail the request (see Alp's `email_notifier.rs` and the
/// `realtime.rs` stub that Daniel replaces).
pub fn apply(state: &AppState, fx: Effects) {
    use crate::boundary::email_notifier::Email;
    use crate::boundary::realtime::{Event, Room};

    for e in fx.emails {
        state.mailer.send(Email {
            to: e.to,
            subject: e.subject,
            body: e.body,
        });
    }
    for ev in fx.events {
        let room = match ev.room {
            RoomKey::Schedule => Room::Schedule,
            RoomKey::User(id) => Room::User(id),
            RoomKey::RoleSupervisor => Room::RoleSupervisor,
        };
        state.hub.publish(room, Event::new(ev.kind, ev.data));
    }
}
