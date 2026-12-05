//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! Integration tests for the `seed` binary (ARCHITECTURE §3 seed data): it runs
//! the real binary against a fresh `#[sqlx::test]` database, then checks the
//! data through SQL and through the API (logins, kiosk keys).

mod common;

use std::process::{Command, Output};

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use chrono_tz::America::Detroit;
use common::TestApp;
use sqlx::PgPool;

/// The connection URL of the test database behind `db`: the server from
/// `DATABASE_URL` with the database name swapped for the test database's.
async fn url_of(db: &PgPool) -> String {
    let name: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(db)
        .await
        .unwrap();
    let base = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let (server, query) = match base.split_once('?') {
        Some((s, q)) => (s.to_string(), format!("?{q}")),
        None => (base.clone(), String::new()),
    };
    let server = &server[..server.rfind('/').expect("URL has a database name")];
    format!("{server}/{name}{query}")
}

async fn run_seed(db: &PgPool, envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_seed"));
    cmd.env("DATABASE_URL", url_of(db).await)
        .env("APP_ENV", "development")
        .env("ORG_TZ", "America/Detroit")
        .env_remove("SEED_DEMO_AT");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.output().expect("seed binary runs")
}

async fn count(db: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

fn this_monday() -> NaiveDate {
    let today = Utc::now().with_timezone(&Detroit).date_naive();
    today - Duration::days(i64::from(today.weekday().num_days_from_monday()))
}

#[sqlx::test]
async fn seed_loads_the_demo_data_on_a_fresh_database(db: PgPool) {
    let out = run_seed(&db, &[]).await;
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "seed failed: {stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("Seed complete."));

    // Stations, kiosks, accounts, worker records.
    assert_eq!(count(&db, "SELECT count(*) FROM stations").await, 3);
    assert_eq!(
        count(&db, "SELECT count(*) FROM kiosks WHERE active").await,
        3
    );
    assert_eq!(
        count(&db, "SELECT count(*) FROM users WHERE role = 'worker'").await,
        9
    );
    assert_eq!(count(&db, "SELECT count(*) FROM workers").await, 10);
    assert_eq!(
        count(&db, "SELECT count(*) FROM workers WHERE NOT active").await,
        1
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM users u LEFT JOIN workers w ON w.user_id = u.id
             WHERE u.username = 'worker9' AND w.id IS NULL"
        )
        .await,
        1,
        "worker9 is left unlinked (FR-1.12)"
    );

    // The generator's inputs: every active worker has availability and a cap.
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM workers w WHERE w.active AND (w.weekly_hour_cap IS NULL
             OR NOT EXISTS (SELECT 1 FROM availability a WHERE a.worker_id = w.id))"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM demand_templates
             WHERE name = 'Standard week' AND effective_from <= current_date AND effective_to >= current_date"
        )
        .await,
        1
    );

    // One published run for this week; next week has none.
    let monday = this_monday();
    let runs: Vec<(i64, NaiveDate, String, i32)> =
        sqlx::query_as("SELECT id, week_start, state, unfilled_count FROM schedule_runs")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(runs.len(), 1);
    let (run_id, week_start, state, unfilled) = runs[0].clone();
    assert_eq!((week_start, state.as_str()), (monday, "published"));
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM scheduled_shifts WHERE run_id = $1 AND state = 'open'",
    )
    .bind(run_id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(i64::from(unfilled), open);
    assert!(open >= 2, "some open shifts to claim");

    // Today has shifts, and some open ones have not started yet.
    let today_start: DateTime<Utc> = sqlx::query_scalar(
        "SELECT (date_trunc('day', now() AT TIME ZONE 'America/Detroit')) AT TIME ZONE 'America/Detroit'",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let today_shifts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM scheduled_shifts WHERE starts_at >= $1 AND starts_at < $1 + interval '1 day'",
    )
    .bind(today_start)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(today_shifts > 0, "today's shifts exist");
    assert!(
        count(
            &db,
            "SELECT count(*) FROM scheduled_shifts WHERE state = 'open' AND starts_at > now()"
        )
        .await
            >= 2
    );

    // No worker is double-booked or over the weekly cap in the seeded week.
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM scheduled_shifts a JOIN scheduled_shifts b
               ON a.worker_id = b.worker_id AND a.id < b.id
              AND a.starts_at < b.ends_at AND b.starts_at < a.ends_at"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM (
               SELECT s.worker_id FROM scheduled_shifts s JOIN workers w ON w.id = s.worker_id
               GROUP BY s.worker_id, w.weekly_hour_cap
               HAVING sum(EXTRACT(EPOCH FROM s.ends_at - s.starts_at)) > w.weekly_hour_cap * 3600
             ) over_cap"
        )
        .await,
        0
    );

    // Supervisor Queue is not empty.
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM time_off_requests WHERE state = 'pending'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM swap_requests WHERE state = 'accepted'"
        )
        .await,
        1
    );

    // Seeded passwords and kiosk keys work through the API.
    let app = TestApp::new(db.clone());
    for name in ["manager", "super", "worker1", "worker9"] {
        app.login(name, name).await;
    }
    let pack_kiosks: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kiosks k JOIN stations s ON s.id = k.station_id
         WHERE s.code = 'PACK' AND k.key_hash = $1",
    )
    .bind(shiftdeck_api::control::auth_controller::hash_token(
        "dev-kiosk-pack",
    ))
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(pack_kiosks, 1);
}

#[sqlx::test]
async fn seed_refuses_a_database_that_already_has_data(db: PgPool) {
    assert!(run_seed(&db, &[]).await.status.success());
    let users_before = count(&db, "SELECT count(*) FROM users").await;

    let again = run_seed(&db, &[]).await;
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("fresh database"));
    assert_eq!(count(&db, "SELECT count(*) FROM users").await, users_before);
}

#[sqlx::test]
async fn seed_refuses_to_run_in_production(db: PgPool) {
    let out = run_seed(&db, &[("APP_ENV", "production")]).await;
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("APP_ENV=production"));
    assert_eq!(count(&db, "SELECT count(*) FROM users").await, 0);
}

#[sqlx::test]
async fn seed_demo_time_can_be_set_and_is_validated(db: PgPool) {
    let bad = run_seed(&db, &[("SEED_DEMO_AT", "6pm")]).await;
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("HH:MM"));

    let ok = run_seed(&db, &[("SEED_DEMO_AT", "09:55")]).await;
    assert!(ok.status.success());
    let kiosk_start: String = sqlx::query_scalar(
        "SELECT to_char(s.starts_at AT TIME ZONE 'America/Detroit', 'HH24:MI')
         FROM scheduled_shifts s JOIN workers w ON w.id = s.worker_id
         WHERE w.badge_id = 'B1006' AND s.demand_slot_id IS NULL",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(kiosk_start, "09:55");
}
