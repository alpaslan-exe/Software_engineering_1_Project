//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! Development seed (`seed` binary): loads the demo data listed in
//! ARCHITECTURE §3 into a **fresh** database. Run it with
//! `docker compose exec api seed` or `cargo run --bin seed`.
//!
//! - Refuses to run when `APP_ENV=production`.
//! - Fresh database only: it stops without changing anything when users or
//!   stations already exist. Reset with `docker compose down -v`, then `up`.
//! - Every date is relative to today in `ORG_TZ`, so the demo works on any day.
//! - `SEED_DEMO_AT=HH:MM` (local time, optional) sets when today's demo block
//!   starts; the default is the next full hour. See [`demo_block`].

use std::{collections::HashMap, process::ExitCode};

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use shiftdeck_api::{
    config::Config,
    control::auth_controller::{hash_password, hash_token},
    MIGRATOR,
};
use sqlx::{postgres::PgPoolOptions, PgConnection};

/// Stations (A4): code, name, zone.
const STATIONS: [(&str, &str, &str); 3] = [
    ("PACK", "Packing", "Warehouse"),
    ("RECV", "Receiving", "Warehouse"),
    ("FRONT", "Front Desk", "Lobby"),
];

/// One kiosk per station, with the dev keys from README §8.
const KIOSKS: [(&str, &str, &str); 3] = [
    ("PACK", "Packing kiosk", "dev-kiosk-pack"),
    ("RECV", "Receiving kiosk", "dev-kiosk-recv"),
    ("FRONT", "Front Desk kiosk", "dev-kiosk-front"),
];

/// A worker record: first name, last name, badge, weekly hour cap, account, active.
struct SeedWorker {
    first: &'static str,
    last: &'static str,
    badge: &'static str,
    cap: i32,
    account: Option<&'static str>,
    active: bool,
}

/// Ten worker records with badges B1001…B1010. Records 1–8 are linked to
/// `worker1`…`worker8`; record 9 is active with no account (to link in User
/// Admin); record 10 is inactive (kiosk "Unknown badge").
const WORKERS: [SeedWorker; 10] = [
    w("Maya", "Chen", "B1001", 24, Some("worker1"), true),
    w("Ben", "Carter", "B1002", 40, Some("worker2"), true),
    w("Chloe", "Nguyen", "B1003", 32, Some("worker3"), true),
    w("David", "Kim", "B1004", 36, Some("worker4"), true),
    w("Emma", "Brooks", "B1005", 28, Some("worker5"), true),
    w("Ana", "Lopez", "B1006", 40, Some("worker6"), true),
    w("Farid", "Haddad", "B1007", 32, Some("worker7"), true),
    w("Grace", "Miller", "B1008", 24, Some("worker8"), true),
    w("Iris", "Patel", "B1009", 30, None, true),
    w("Jack", "Moreno", "B1010", 32, None, false),
];

const fn w(
    first: &'static str,
    last: &'static str,
    badge: &'static str,
    cap: i32,
    account: Option<&'static str>,
    active: bool,
) -> SeedWorker {
    SeedWorker {
        first,
        last,
        badge,
        cap,
        account,
        active,
    }
}

/// A demand slot definition: station, weekdays (ISO), start (h, m), end (h, m), head-count.
type SlotDef = (&'static str, &'static [u32], (u32, u32), (u32, u32), i32);

/// An inserted demand slot: id, station code, weekday, start, end, head-count.
type Slot = (i64, &'static str, u32, NaiveTime, NaiveTime, i32);

/// An availability window: worker index, ISO weekday, start, end, preference.
type Window = (usize, u32, NaiveTime, NaiveTime, &'static str);

/// "Standard week" demand.
const SLOTS: [SlotDef; 5] = [
    ("PACK", &[1, 2, 3, 4, 5], (6, 0), (14, 0), 2),
    ("PACK", &[1, 2, 3, 4, 5], (14, 0), (22, 0), 1),
    ("RECV", &[1, 2, 3, 4, 5], (8, 0), (16, 0), 1),
    ("FRONT", &[1, 2, 3, 4, 5], (9, 0), (17, 0), 1),
    ("FRONT", &[6, 7], (10, 0), (16, 0), 2),
];

/// A planned row of `scheduled_shifts` before it is inserted.
#[derive(Clone)]
struct Planned {
    slot_id: Option<i64>,
    station: &'static str,
    /// Index into [`WORKERS`]; `None` = open shift.
    worker: Option<usize>,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    /// Role in the demo, used by the swap and the summary.
    tag: &'static str,
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("seed: {err}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<String, String> {
    let cfg = Config::from_env()?;
    if cfg.is_production() {
        return Err("refusing to seed: APP_ENV=production".into());
    }
    let demo_at = match std::env::var("SEED_DEMO_AT") {
        Ok(v) if !v.trim().is_empty() => Some(
            NaiveTime::parse_from_str(v.trim(), "%H:%M")
                .map_err(|_| "SEED_DEMO_AT must look like HH:MM (24-hour, local)".to_string())?,
        ),
        _ => None,
    };
    let db = PgPoolOptions::new()
        .max_connections(2)
        .connect(&cfg.database_url)
        .await
        .map_err(|e| format!("database connection failed: {e}"))?;
    MIGRATOR
        .run(&db)
        .await
        .map_err(|e| format!("migrations failed: {e}"))?;

    let mut tx = db.begin().await.map_err(db_err)?;
    let has_data: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM users) OR EXISTS (SELECT 1 FROM stations)",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    if has_data {
        return Err(
            "the database already has data; the seed only runs on a fresh database \
             (reset with `docker compose down -v`, then `docker compose up`)"
                .into(),
        );
    }
    let summary = seed(&mut tx, cfg.org_tz, Utc::now(), demo_at).await?;
    tx.commit().await.map_err(db_err)?;
    Ok(summary)
}

fn db_err(e: sqlx::Error) -> String {
    format!("database error: {e}")
}

/// Inserts all demo data inside one transaction and returns a printable summary.
async fn seed(
    tx: &mut PgConnection,
    tz: Tz,
    now: DateTime<Utc>,
    demo_at: Option<NaiveTime>,
) -> Result<String, String> {
    let local_now = now.with_timezone(&tz);
    let today = local_now.date_naive();
    let week_start = monday_of(today);

    // ---------- Stations and kiosks ----------
    let mut station_ids: HashMap<&str, i64> = HashMap::new();
    for (code, name, zone) in STATIONS {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO stations (code, name, zone) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(code)
        .bind(name)
        .bind(zone)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
        station_ids.insert(code, id);
    }
    for (code, name, key) in KIOSKS {
        sqlx::query("INSERT INTO kiosks (station_id, name, key_hash) VALUES ($1, $2, $3)")
            .bind(station_ids[code])
            .bind(name)
            .bind(hash_token(key))
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }

    // ---------- Accounts (password = username, dev only) ----------
    let mut accounts = vec![("manager", "manager"), ("super", "supervisor")];
    for i in 1..=9 {
        accounts.push((worker_username(i), "worker"));
    }
    let mut user_ids: HashMap<&str, i64> = HashMap::new();
    for &(username, role) in &accounts {
        let hash = hash_password(username).map_err(|_| "password hashing failed".to_string())?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO users (username, password_hash, role) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(username)
        .bind(hash)
        .bind(role)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
        user_ids.insert(username, id);
    }
    let manager_id = user_ids["manager"];

    // ---------- Worker records ----------
    let mut worker_ids = Vec::with_capacity(WORKERS.len());
    for sw in &WORKERS {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO workers (user_id, first_name, last_name, email, badge_id, active, weekly_hour_cap)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
        )
        .bind(sw.account.map(|a| user_ids[a]))
        .bind(sw.first)
        .bind(sw.last)
        .bind(format!("{}.{}@shiftdeck.local", sw.first, sw.last).to_lowercase())
        .bind(sw.badge)
        .bind(sw.active)
        .bind(sw.cap)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
        worker_ids.push(id);
    }

    // ---------- Availability (every active worker; the generator needs it) ----------
    let windows = availability();
    for (wi, wd, start, end, pref) in &windows {
        sqlx::query(
            "INSERT INTO availability (worker_id, weekday, start_time, end_time, preference)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(worker_ids[*wi])
        .bind(*wd as i16)
        .bind(*start)
        .bind(*end)
        .bind(*pref)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }

    // ---------- Demand template "Standard week", effective for the current year ----------
    let year = today.year();
    let template_id: i64 = sqlx::query_scalar(
        "INSERT INTO demand_templates (name, effective_from, effective_to, created_by)
         VALUES ('Standard week', $1, $2, $3) RETURNING id",
    )
    .bind(NaiveDate::from_ymd_opt(year, 1, 1).expect("valid date"))
    .bind(NaiveDate::from_ymd_opt(year, 12, 31).expect("valid date"))
    .bind(manager_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    // (slot id, station code, weekday, start, end, head-count)
    let mut slots = Vec::new();
    for (code, days, (sh, sm), (eh, em), heads) in SLOTS {
        let start = hm(sh, sm);
        let end = hm(eh, em);
        for &wd in days {
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO demand_slots (template_id, station_id, weekday, start_time, end_time, head_count)
                 VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
            )
            .bind(template_id)
            .bind(station_ids[code])
            .bind(wd as i16)
            .bind(start)
            .bind(end)
            .bind(heads)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;
            slots.push((id, code, wd, start, end, heads));
        }
    }

    // ---------- Published run for the current week ----------
    let base = demo_block_start(local_now, demo_at);
    let planned = plan_current_week(tz, today, week_start, base, &slots, &windows);

    let run_id: i64 = sqlx::query_scalar(
        "INSERT INTO schedule_runs (template_id, week_start, state, inputs_hash, created_by, created_at, published_at)
         VALUES ($1, $2, 'published', 'seed', $3, $4, $4) RETURNING id",
    )
    .bind(template_id)
    .bind(week_start)
    .bind(manager_id)
    .bind(now)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    let mut shift_ids: HashMap<&str, i64> = HashMap::new();
    let mut filled_minutes = 0i64;
    let mut total_minutes = 0i64;
    let mut open_count = 0i32;
    let mut completed = 0usize;
    let mut on_floor = 0usize;
    for (i, p) in planned.iter().enumerate() {
        let minutes = (p.ends_at - p.starts_at).num_minutes();
        total_minutes += minutes;
        let worker_id = p.worker.map(|wi| worker_ids[wi]);
        if worker_id.is_some() {
            filled_minutes += minutes;
        } else {
            open_count += 1;
        }
        // Past shifts already happened: give them a clock-in/out record so
        // Timesheets and the CSV export have data; shifts in progress are on
        // the floor (Live Roster).
        let (in_off, out_off) = CLOCK_OFFSETS[i % CLOCK_OFFSETS.len()];
        let clock_in = p.starts_at + Duration::minutes(in_off);
        let clock_out = p.ends_at + Duration::minutes(out_off);
        let state = match worker_id {
            None => "open",
            Some(_) if clock_out <= now => "completed",
            Some(_) => "scheduled",
        };
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO scheduled_shifts (run_id, demand_slot_id, station_id, worker_id, starts_at, ends_at, state)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
        )
        .bind(run_id)
        .bind(p.slot_id)
        .bind(station_ids[p.station])
        .bind(worker_id)
        .bind(p.starts_at)
        .bind(p.ends_at)
        .bind(state)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
        if !p.tag.is_empty() {
            shift_ids.insert(p.tag, id);
        }
        let Some(worker_id) = worker_id else { continue };
        if state == "completed" {
            sqlx::query(
                "INSERT INTO shifts (worker_id, station_id, scheduled_shift_id, clock_in, clock_out,
                                     close_kind, is_late, is_early)
                 VALUES ($1, $2, $3, $4, $5, 'tap', $6, $7)",
            )
            .bind(worker_id)
            .bind(station_ids[p.station])
            .bind(id)
            .bind(clock_in)
            .bind(clock_out)
            .bind(in_off > 5)
            .bind(out_off < -5)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
            completed += 1;
        } else if clock_in <= now && p.starts_at <= now {
            sqlx::query(
                "INSERT INTO shifts (worker_id, station_id, scheduled_shift_id, clock_in, is_late)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(worker_id)
            .bind(station_ids[p.station])
            .bind(id)
            .bind(clock_in)
            .bind(in_off > 5)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
            on_floor += 1;
        }
    }
    let coverage = if total_minutes == 0 {
        0.0
    } else {
        (filled_minutes as f64 * 1000.0 / total_minutes as f64).round() / 10.0
    };
    sqlx::query("UPDATE schedule_runs SET coverage_pct = $1, unfilled_count = $2 WHERE id = $3")
        .bind(coverage)
        .bind(open_count)
        .bind(run_id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;

    // ---------- Supervisor Queue: one pending time-off, one accepted swap ----------
    sqlx::query(
        "INSERT INTO time_off_requests (worker_id, start_date, end_date, reason, created_at)
         VALUES ($1, $2, $2, 'Family appointment', $3)",
    )
    .bind(worker_ids[4])
    .bind(today)
    .bind(now - Duration::hours(2))
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    sqlx::query(
        "INSERT INTO swap_requests (requester_worker_id, counterpart_worker_id, offered_shift_id,
                                    wanted_shift_id, state, created_at, accepted_at)
         VALUES ($1, $2, $3, $4, 'accepted', $5, $6)",
    )
    .bind(worker_ids[2])
    .bind(worker_ids[3])
    .bind(shift_ids["swap_offered"])
    .bind(shift_ids["swap_wanted"])
    .bind(now - Duration::hours(3))
    .bind(now - Duration::hours(1))
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    Ok(summary(
        tz, week_start, base, &planned, coverage, open_count, completed, on_floor,
    ))
}

/// (clock-in offset, clock-out offset) in minutes against the scheduled times,
/// cycled over past shifts: some on time, one late (+7), one early (−8).
const CLOCK_OFFSETS: [(i64, i64); 6] = [(-3, 2), (2, -8), (7, 0), (-1, 5), (0, 1), (4, -2)];

fn worker_username(i: usize) -> &'static str {
    [
        "worker1", "worker2", "worker3", "worker4", "worker5", "worker6", "worker7", "worker8",
        "worker9",
    ][i - 1]
}

fn hm(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).expect("valid time")
}

/// The Monday of the ISO week that contains `day`.
fn monday_of(day: NaiveDate) -> NaiveDate {
    day - Duration::days(i64::from(day.weekday().num_days_from_monday()))
}

/// A local date and time in `tz` as a UTC instant. In the spring-forward gap
/// the time does not exist, so the next valid instant (one hour later) is used.
fn at(tz: Tz, date: NaiveDate, time: NaiveTime) -> DateTime<Utc> {
    let naive = date.and_time(time);
    tz.from_local_datetime(&naive)
        .earliest()
        .or_else(|| {
            tz.from_local_datetime(&(naive + Duration::hours(1)))
                .earliest()
        })
        .expect("a valid local time")
        .with_timezone(&Utc)
}

/// Availability windows for the seed.
/// Every active worker has weekday windows; weekends are covered by two
/// workers only, so a generated week has some unfilled slots to show.
fn availability() -> Vec<Window> {
    let mut out = Vec::new();
    for (wi, sw) in WORKERS.iter().enumerate() {
        if !sw.active {
            continue;
        }
        // Grace (index 7) does not work Fridays.
        let last_weekday = if wi == 7 { 4 } else { 5 };
        for wd in 1..=last_weekday {
            let pref = if (wi as u32 + wd).is_multiple_of(3) {
                "preferred"
            } else {
                "available"
            };
            out.push((wi, wd, hm(6, 0), hm(22, 0), pref));
        }
    }
    out.push((1, 6, hm(8, 0), hm(18, 0), "preferred")); // Ben, Saturday
    out.push((6, 7, hm(8, 0), hm(18, 0), "available")); // Farid, Sunday
    out
}

/// When today's demo block starts: `SEED_DEMO_AT` if set, else the next full hour.
fn demo_block_start(local_now: DateTime<Tz>, demo_at: Option<NaiveTime>) -> DateTime<Utc> {
    let tz = local_now.timezone();
    let today = local_now.date_naive();
    match demo_at {
        Some(t) => at(tz, today, t),
        None => {
            let next = local_now
                .with_minute(0)
                .and_then(|d| d.with_second(0))
                .and_then(|d| d.with_nanosecond(0))
                .expect("valid time")
                + Duration::hours(1);
            next.with_timezone(&Utc)
        }
    }
}

/// Today's demo block, relative to its start `b` (shifts in hours from `b`):
///
/// | Tag | Worker | Station | Hours | Demo use |
/// | --- | --- | --- | --- | --- |
/// | `kiosk` | Ana (worker6, B1006) | PACK | b … b+4 | tap in at b+7 min = "7 min late"; Live Roster |
/// | `w1_own` | Maya (worker1) | RECV | b+1 … b+3 | worker1's shift to offer in a swap |
/// | `w2_own` | Ben (worker2) | FRONT | b+1 … b+3 | worker2's shift, wanted in that swap |
/// | `time_off` | Emma (worker5) | FRONT | b+1 … b+3 | approving her pending time off reopens it |
/// | `swap_offered` / `swap_wanted` | Chloe / David | RECV / PACK | b+3 … b+5 | the seeded accepted swap |
/// | `open_a` | — | PACK | b+3 … b+5 | worker1 claims it |
/// | `open_b` | — | RECV | b+5 … b+7 | worker1's next claim goes over the cap |
///
/// Maya has a 24 h cap and 20 h of shifts on other days this week, so after her
/// 2 h shift and claiming `open_a` she is at exactly 24 h; `open_b` would take
/// her to 26 h (FR-3.3.2). None of these overlap for the same worker.
fn demo_block(b: DateTime<Utc>) -> Vec<Planned> {
    let h = |n: i64| b + Duration::hours(n);
    let p = |tag, station, worker: Option<usize>, from: i64, to: i64| Planned {
        slot_id: None,
        station,
        worker,
        starts_at: h(from),
        ends_at: h(to),
        tag,
    };
    vec![
        p("kiosk", "PACK", Some(5), 0, 4),
        p("w1_own", "RECV", Some(0), 1, 3),
        p("w2_own", "FRONT", Some(1), 1, 3),
        p("time_off", "FRONT", Some(4), 1, 3),
        p("swap_offered", "RECV", Some(2), 3, 5),
        p("swap_wanted", "PACK", Some(3), 3, 5),
        p("open_a", "PACK", None, 3, 5),
        p("open_b", "RECV", None, 5, 7),
    ]
}

/// Plans every row of the current week's published run: today's demo block,
/// Maya's 20 h on other days, and the template's slots for each day, filled
/// much like the generator would (FR-5.3.2): a window must contain the
/// slot, the cap must hold, one shift per worker per day; `preferred` first,
/// then fewest minutes, then lowest index. Units nobody can take stay open.
fn plan_current_week(
    tz: Tz,
    today: NaiveDate,
    week_start: NaiveDate,
    base: DateTime<Utc>,
    slots: &[Slot],
    windows: &[Window],
) -> Vec<Planned> {
    let mut planned = demo_block(base);
    let mut minutes = vec![0i64; WORKERS.len()];
    let mut busy: Vec<(usize, NaiveDate)> = Vec::new();
    for p in &planned {
        if let Some(wi) = p.worker {
            minutes[wi] += (p.ends_at - p.starts_at).num_minutes();
            busy.push((wi, p.starts_at.with_timezone(&tz).date_naive()));
        }
    }

    // Maya (index 0): 8 h + 8 h + 4 h on the first three days that are not today.
    let other_days: Vec<NaiveDate> = (0..7)
        .map(|d| week_start + Duration::days(d))
        .filter(|d| *d != today)
        .take(3)
        .collect();
    for (day, hours) in other_days.iter().zip([8, 8, 4]) {
        let starts_at = at(tz, *day, hm(6, 0));
        planned.push(Planned {
            slot_id: None,
            station: "PACK",
            worker: Some(0),
            starts_at,
            ends_at: starts_at + Duration::hours(hours),
            tag: "",
        });
        minutes[0] += hours * 60;
        busy.push((0, *day));
    }

    // Template slots, expanded into head-count units. Today's units are filled
    // first, so the Live Roster has people on the floor right after seeding;
    // then the rest by start time, then station code.
    let mut units = Vec::new();
    for &(slot_id, code, wd, start, end, heads) in slots {
        let day = week_start + Duration::days(i64::from(wd) - 1);
        for _ in 0..heads {
            units.push((at(tz, day, start), code, slot_id, day, wd, start, end));
        }
    }
    units.sort_by(|a, b| {
        (a.3 != today)
            .cmp(&(b.3 != today))
            .then(a.0.cmp(&b.0))
            .then(a.1.cmp(b.1))
    });

    for (starts_at, code, slot_id, day, wd, start, end) in units {
        let ends_at = at(tz, day, end);
        let unit_minutes = (ends_at - starts_at).num_minutes();
        let mut best: Option<(bool, i64, usize)> = None;
        // Maya's week is fixed above, so she is not a candidate.
        for (wi, sw) in WORKERS.iter().enumerate().skip(1) {
            if !sw.active || busy.contains(&(wi, day)) {
                continue;
            }
            if minutes[wi] + unit_minutes > i64::from(sw.cap) * 60 {
                continue;
            }
            let Some(pref) = windows
                .iter()
                .find(|(w, d, s, e, p)| {
                    *w == wi && *d == wd && *s <= start && end <= *e && *p != "unavailable"
                })
                .map(|(.., p)| *p == "preferred")
            else {
                continue;
            };
            let key = (!pref, minutes[wi], wi);
            if best.is_none_or(|b| key < b) {
                best = Some(key);
            }
        }
        let worker = best.map(|(_, _, wi)| wi);
        if let Some(wi) = worker {
            minutes[wi] += unit_minutes;
            busy.push((wi, day));
        }
        planned.push(Planned {
            slot_id: Some(slot_id),
            station: code,
            worker,
            starts_at,
            ends_at,
            tag: "",
        });
    }
    planned
}

#[allow(clippy::too_many_arguments)]
fn summary(
    tz: Tz,
    week_start: NaiveDate,
    base: DateTime<Utc>,
    planned: &[Planned],
    coverage: f64,
    open_count: i32,
    completed: usize,
    on_floor: usize,
) -> String {
    let local = |t: DateTime<Utc>| t.with_timezone(&tz).format("%a %H:%M").to_string();
    let find = |tag: &str| planned.iter().find(|p| p.tag == tag).expect("demo shift");
    let line = |tag: &str, what: &str| {
        let p = find(tag);
        format!(
            "  {what}: {} {}–{}\n",
            p.station,
            local(p.starts_at),
            local(p.ends_at)
        )
    };
    let mut s = String::new();
    s.push_str("Seed complete.\n");
    s.push_str("  Accounts (password = username): manager, super, worker1 … worker9 (worker9 is not linked)\n");
    s.push_str("  Kiosks: /kiosk?key=dev-kiosk-pack | dev-kiosk-recv | dev-kiosk-front\n");
    s.push_str("  Badges: B1001 … B1009 active, B1010 inactive\n");
    s.push_str(&format!(
        "  Published week of {week_start}: {} shifts, {open_count} open, coverage {coverage}%; {completed} past shifts clocked, {on_floor} on the floor now\n",
        planned.len()
    ));
    s.push_str(&format!(
        "  Next week ({}) is empty: generate and publish it in the demo\n",
        week_start + Duration::days(7)
    ));
    s.push_str(&format!("Today's demo block starts {}:\n", local(base)));
    s.push_str(&line(
        "kiosk",
        "Ana (B1006) kiosk shift, tap 7 min after start",
    ));
    s.push_str(&line("w1_own", "worker1's shift (offer in a swap)"));
    s.push_str(&line("w2_own", "worker2's shift (ask for in that swap)"));
    s.push_str(&line("open_a", "open shift worker1 can claim"));
    s.push_str(&line("open_b", "open shift that puts worker1 over the cap"));
    s.push_str(&line(
        "time_off",
        "worker5's shift reopened by approving her time off",
    ));
    s.push_str("  Supervisor Queue: 1 pending time-off (worker5, today), 1 accepted swap (worker3 <-> worker4)\n");
    if base.with_timezone(&tz).hour() > 16 {
        s.push_str("Note: the demo block runs past midnight; set SEED_DEMO_AT earlier to keep it in today.\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Weekday;
    use chrono_tz::America::Detroit;

    fn plan_for(now: DateTime<Utc>) -> (NaiveDate, Vec<Planned>) {
        let today = now.with_timezone(&Detroit).date_naive();
        let week_start = monday_of(today);
        let mut slots = Vec::new();
        let mut id = 1;
        for (code, days, (sh, sm), (eh, em), heads) in SLOTS {
            for &wd in days {
                slots.push((id, code, wd, hm(sh, sm), hm(eh, em), heads));
                id += 1;
            }
        }
        let base = demo_block_start(now.with_timezone(&Detroit), None);
        let plan = plan_current_week(Detroit, today, week_start, base, &slots, &availability());
        (week_start, plan)
    }

    #[test]
    fn monday_of_handles_every_weekday() {
        let sunday = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        let monday = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        assert_eq!(monday_of(sunday), monday);
        assert_eq!(monday_of(monday), monday);
        assert_eq!(monday_of(monday).weekday(), Weekday::Mon);
    }

    #[test]
    fn demo_block_defaults_to_the_next_full_hour() {
        let now = Utc.with_ymd_and_hms(2026, 12, 6, 20, 41, 13).unwrap(); // 15:41 in Detroit
        let base = demo_block_start(now.with_timezone(&Detroit), None);
        assert_eq!(
            base.with_timezone(&Detroit).format("%H:%M").to_string(),
            "16:00"
        );
        let set = demo_block_start(now.with_timezone(&Detroit), Some(hm(17, 55)));
        assert_eq!(
            set.with_timezone(&Detroit).format("%H:%M").to_string(),
            "17:55"
        );
    }

    #[test]
    fn plan_respects_caps_and_one_shift_per_day_on_every_weekday() {
        // Seed on each day of a week, including Sunday (the demo day).
        for day in 0..7 {
            let now = Utc.with_ymd_and_hms(2026, 11, 30, 18, 10, 0).unwrap() + Duration::days(day);
            let (_, plan) = plan_for(now);
            let mut minutes = vec![0i64; WORKERS.len()];
            let mut days: Vec<(usize, NaiveDate)> = Vec::new();
            for p in &plan {
                assert!(p.ends_at > p.starts_at);
                if let Some(wi) = p.worker {
                    assert!(WORKERS[wi].active, "inactive worker scheduled");
                    minutes[wi] += (p.ends_at - p.starts_at).num_minutes();
                    let d = p.starts_at.with_timezone(&Detroit).date_naive();
                    assert!(!days.contains(&(wi, d)), "two shifts on {d} for {wi}");
                    days.push((wi, d));
                }
            }
            for (wi, sw) in WORKERS.iter().enumerate() {
                assert!(
                    minutes[wi] <= i64::from(sw.cap) * 60,
                    "{} over cap",
                    sw.first
                );
            }
            // Maya: exactly 22 h scheduled, so claiming open_a (2 h) reaches 24 h.
            assert_eq!(minutes[0], 22 * 60);
            assert!(plan
                .iter()
                .any(|p| p.worker.is_none() && p.slot_id.is_some()));
        }
    }

    #[test]
    fn every_active_worker_has_availability() {
        let windows = availability();
        for (wi, sw) in WORKERS.iter().enumerate() {
            assert_eq!(windows.iter().any(|w| w.0 == wi), sw.active, "{}", sw.first);
        }
    }
}
