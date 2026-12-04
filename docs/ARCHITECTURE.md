# ShiftDeck — Architecture & Implementation Plan (Step 3)

Author: Daniel Skliarov · Dec 3, 2026 · This file is the team's official copy of the architecture plan. Change it only by pull request.

## Summary

Step 3 is due **Monday, Dec 7, 2026**, about 3.5 days after this plan, so we build a **demo-first cut** of a complete design. The Step 3 brief (2.5) allows this: the design must be complete, but only the main functionality has to be implemented and demoed.

- **Stack (locked):** Axum + SQLx + tokio on Rust, PostgreSQL 16, React + Vite in plain JavaScript, lettre + Mailpit for email, `cargo test` / `#[sqlx::test]` + Vitest.
- **Four full-stack parts, one owner each.** Each owner builds their part's tables, Rust endpoints, React screens and tests.
- **Tier A** = must work in the recorded demo. **Tier B** = build only if Tier A is merged. **Tier C** = designed here, not implemented. TRACEABILITY gets a Status column so the report says which is which.
- **Locked decisions are unchanged.** Nothing in the report's requirements has to change. The only report additions are the implementation status, the authors and the test results.

| Part | Owner | Control classes | Screens | Step 3 test duty |
| --- | --- | --- | --- | --- |
| P1 Clock & Roster | Daniel | ClockController, RosterController, TimesheetController | Clock Kiosk, Live Roster, Timesheets | Black-box (EC + BVA) and basis-path tests on `ClockController.handleBadgeTap()` |
| P2 Scheduling | Jimmie | ScheduleController | Schedule Builder | Basis-path tests on the generator |
| P3 Worker self-service & swaps | Yaseen | ShiftClaimController, AvailabilityController, SwapController | Worker Home, My Schedule, Open Shifts, Availability, Swap Inbox, Supervisor Queue (page + swap panel) | Integration tests on claims and swaps |
| P4 Accounts, platform & time off | Alp | AuthController, AccountController, TimeOffController | Log In, User Admin, Time Off, Supervisor Queue (time-off panel) | Integration tests on auth and time off |

On Friday morning (Dec 4) each part also builds one piece of the shared foundation, in parallel: **P4** the Axum skeleton, Docker Compose, CI and auth; **P2** the schema and seed data; **P3** the web client skeleton; **P1** the WebSocket hub. Nobody waits on a single person.

## 1. Stack

The stack below is final and goes into README §2 in Daniel's docs/architecture-plan PR tonight.

| Layer | Choice | Notes |
| --- | --- | --- |
| Web framework | **Axum 0.7** on tokio | Router, extractors, built-in WebSocket upgrade |
| Database access | **SQLx 0.8** (postgres, runtime-tokio, chrono, migrate) | Use the runtime functions `sqlx::query_as::<_, T>(sql)`, not the `query!` macros. With the macros CI needs a live DB or `.sqlx` offline data at compile time, and we have no time for that. Migrations run on start-up with `sqlx::migrate!()` |
| Database | **PostgreSQL 16** | Container port bound to 127.0.0.1 only (NFR-4.4) |
| Passwords | **argon2** crate (argon2id, random salt) | NFR-4.1 |
| Sessions | Our own `sessions` table + HttpOnly cookie `sd_session` | 30-min idle timeout checked on every request (NFR-4.3). About 60 lines; simpler to explain in the report than a session crate |
| Time | **chrono** + **chrono-tz**, `ORG_TZ=America/Detroit` | Instants stored as `timestamptz`; shift, slot and availability times are local time |
| Email | **lettre** (SMTP) + **Mailpit** in Compose | IR-3.1. Sends run in a background task, so a mail failure never fails a request |
| Realtime | Axum WebSocket + a small in-process hub (`tokio::sync::broadcast` per room) | NFR-2.2. No socket.io |
| Errors / logs | `thiserror`, `tracing` + `tracing-subscriber` |  |
| JSON | `serde` with `rename_all = "camelCase"` |  |
| Frontend | **React 18 + Vite**, plain JavaScript (`.jsx`), **React Router 6** | Native `fetch` wrapper, no state library. Native HTML5 drag-and-drop for the Schedule Builder |
| Styling | Plain CSS with variables, mobile-first | NFR-1.1 (360 px) |
| Tests | `cargo test` + `#[sqlx::test]` (a fresh DB per test, migrations applied); **Vitest** + Testing Library |  |
| Lint | `cargo fmt --check`, `cargo clippy -D warnings`, ESLint | NFR-5.2 |

## 2. Repo layout

The API is **one crate** (no Cargo workspace), with folders named after the EBC stereotypes as Step 3 brief 3.1.2 suggests. Each file is named after its design class, so the traceability Code column can cite file paths directly. The empty `routes/ realtime/ domain/ db/ auth/` folders in the repo are replaced by the layout below, and README §5 is updated in the same PR. Owners are shown as `[P1]`…`[P4]`.

```
apps/api/
  Cargo.toml
  migrations/0001_init.sql            [P2] whole MVP schema (section 3); later: one new file per change, by the table owner
  src/
    main.rs                           [P4] config, pool, migrate, spawn jobs, serve
    lib.rs                            [P4] pub fn app(state) -> Router   (tests build the app from here)
    config.rs  state.rs  error.rs     [P4] AppState { db, hub, mailer, cfg } · AppError (section 4)
    boundary/                         «boundary» server side
      http/mod.rs                     [P4] merges every module's routes() (all stubs created on day 1)
      http/extract.rs                 [P4] CurrentUser, require_role(), KioskAuth extractors
      http/auth.rs  accounts.rs  workers.rs  time_off.rs        [P4]
      http/kiosk.rs  roster.rs  timesheets.rs                   [P1]
      http/templates.rs  schedule.rs  stations.rs              [P2]
      http/me.rs  open_shifts.rs  availability.rs  swaps.rs    [P3]
      http/sim.rs                     [P4] dev-only (C3)
      realtime.rs                     [P1] /api/ws endpoint + Hub (EBC: LiveRosterUI's server side)
      email_notifier.rs               [P4] EmailNotifier (boundary #14)
    control/                          «control» one file per control class (report 8.1)
      auth_controller.rs  account_controller.rs  time_off_controller.rs            [P4]
      clock_controller.rs  roster_controller.rs  timesheet_controller.rs           [P1]
      schedule_controller.rs  generator.rs (pure fn, no DB)                        [P2]
      shift_claim_controller.rs  availability_controller.rs  swap_controller.rs  [P3]
    entity/                           «entity» one file per entity: struct + its SQL
      employee.rs  worker.rs  time_off_request.rs                                  [P4]
      station.rs  kiosk.rs  shift.rs  live_roster.rs  timesheet.rs                 [P1]
      demand_template.rs (+ DemandSlot)  schedule_run.rs  scheduled_shift.rs       [P2]
      availability.rs  swap_request.rs                                             [P3]
    jobs.rs                           [P1] nightly auto-close (FR-2.5) + every-minute missed marker (FR-2.4.1)
    bin/seed.rs                       [P2] dev seed; refuses when APP_ENV=production
  tests/                              integration tests, one file per part (p1_clock_blackbox.rs, p1_clock_basis_path.rs, …)
  Dockerfile                          [P4]
apps/web/
  package.json  vite.config.js (proxy /api -> api:3000, ws too)  eslint.config.js    [P3]
  src/
    main.jsx  App.jsx  routes.jsx     [P3] one route per screen, all 14 stubbed on day 1
    api/client.js                     [P3] fetch wrapper: JSON, cookie, throws ApiError {status, code, message, details}
    api/realtime.js                   [P1] useRoom(room, onEvent) hook over one shared WebSocket
    auth/AuthContext.jsx  RequireRole.jsx                                            [P3] (talks to P4's /api/me)
    components/                       [P3] Layout + role menus, ErrorBanner, ShiftCard, DataTable, Confirm
    pages/                            «boundary» one file per screen (IR-1.x)
      ClockKiosk.jsx  LiveRoster.jsx  Timesheets.jsx                                   [P1]
      ScheduleBuilder.jsx  (+ components/builder/*)                                    [P2]
      WorkerHome.jsx  MySchedule.jsx  OpenShifts.jsx  Availability.jsx  SwapInbox.jsx  SupervisorQueue.jsx  [P3]
      LogIn.jsx  UserAdmin.jsx  TimeOff.jsx  (+ components/TimeOffApprovalPanel.jsx)   [P4]
    styles/app.css                    [P3]
  tests/                              Vitest, per page
apps/simulator/                       [P4] tiny script calling POST /api/sim/tick every N seconds (Tier B)
docs/testing/                         test case tables + results (section 11)
docker-compose.yml  .github/workflows/ci.yml  .github/pull_request_template.md     [P4]
```

**Mapping to the design model.** There are 14 boundary classes: the 13 screen pages plus `EmailNotifier`. `ClockKioskUI` and `LiveRosterUI` from the class diagram are `ClockKiosk.jsx` and `LiveRoster.jsx`, with their methods kept as named functions (`tapBadge`, `isRepeatTap`, `showWelcome`, …). The 10 control classes are the 10 `*_controller.rs` files. The entity files mirror the data dictionary.

**Remaining control classes in the class diagram (open question 6).** Don't redraw them now. Each controller's key public methods are listed in its part (section 7) and documented in rustdoc. Drawing the other 9 controllers in the class diagram is an optional Sunday task, only if there is time.

## 3. Database schema

The whole MVP schema is one migration, `0001_init.sql`, with 13 tables. It was checked on PostgreSQL 16 on Dec 3: valid rows insert, and every constraint below rejects the bad row it is meant to stop. Jimmie (P2) commits it as is. After that, each owner adds a **new** migration file for changes to their own tables and never edits 0001.

| Table | Owner | Holds | Rules enforced by the database |
| --- | --- | --- | --- |
| `users` | P4 | Accounts (Employee): username, argon2 hash, role, active | Unique username; role is one of 3 (FR-1.3) |
| `workers` | P4 | Worker records: name, email, badge, active, weekly hour cap; `user_id` link | Unique badge (FR-1.9.1); unique `user_id` = 0..1–0..1 link (FR-1.7); cap NULL = missing (FR-5.3.1) |
| `sessions` | P4 | Login sessions: SHA-256 of the cookie token, `last_seen_at` | Deleted with the user |
| `stations`, `kiosks` | P1 (seeded by P2) | Stations (A4); one kiosk per row with station + SHA-256 of its key | Unique station code, unique key hash (NFR-4.5) |
| `shifts` | P1 | Actual clock-in/out pairs, close kind/reason, flags | **At most one open shift per worker** (partial unique index, NFR-3.1); clock-out ≥ clock-in |
| `demand_templates`, `demand_slots` | P2 | Template (name, effective dates) and slots (station, ISO weekday 1–7, start, end, head-count) | Head-count ≥ 1; end > start (FR-5.1.1–5.1.2, A5) |
| `schedule_runs` | P2 | One generation: week start, draft/published, inputs hash, coverage %, unfilled count | Week start is a Monday (FR-5.3.4); **one draft and one published run per week** (FR-5.3.5) |
| `scheduled_shifts` | P2 | Planned shifts; `worker_id` NULL = open shift | `state = 'open'` exactly when `worker_id` is NULL; end > start |
| `availability` | P3 | Weekday windows with preference | end > start (FR-3.6.1) |
| `swap_requests` | P3 | Offered + wanted shift, requester, counterpart, state | Two different workers and two different shifts |
| `time_off_requests` | P4 | Date range, reason, state, decider | end ≥ start (FR-3.4.1) |

**State values.**

- `scheduled_shifts.state`: `scheduled` (has a worker) · `open` (no worker) · `missed` (no clock-in 15 min after start, set by P1's job) · `completed` (linked shift clocked out) · `superseded` / `canceled` reserved for v1 (NFR-3.3).
- `swap_requests.state`: `pending` → `accepted` (counterpart) → `approved` / `denied` (supervisor); also `declined`, `canceled`, `stale`.
- `time_off_requests.state`: `pending` → `approved` / `denied`, or `canceled` by the worker while pending.
- `schedule_runs.state`: `draft` → `published` (locked, FR-5.5.1).

**Design choice: unfilled head-counts are stored as open rows in the draft.** The generator writes one `scheduled_shifts` row per head-count unit, with `worker_id` NULL where nobody fits. Coverage, the unfilled list and dragging a worker onto an unfilled slot then all use the same rows. Publishing only flips the run to `published`, which turns those rows into claimable open shifts, exactly as FR-5.5 says. Open Shifts (FR-3.2) lists only rows from published runs.

**Seed data** (`cargo run --bin seed`, P2; refuses when `APP_ENV=production`). Dates are relative to today, so the demo works on any day:

- 3 stations (`PACK` Packing, `RECV` Receiving, `FRONT` Front Desk) and 3 kiosks with dev keys `dev-kiosk-pack`, `dev-kiosk-recv`, `dev-kiosk-front`.
- Accounts from README §8 (`manager`, `super`, `worker1`) plus `worker2` … `worker8`. Password = username, dev only. Workers 1–10 have badges `B1001` … `B1010` and caps of 24–40 h. One worker account (`worker9`) is left unlinked to show FR-1.12. One worker record is inactive, for the kiosk "Unknown badge" case.
- Availability for every active worker, one demand template "Standard week" (effective for the current year).
- A **published** run for the current week, including today's shifts, so the kiosk late/early and missed flags, My Schedule, Open Shifts and swaps have data. The **next** week is left empty so the demo can generate and publish it live.
- One pending time-off request and one accepted swap, so the Supervisor Queue is not empty.

```sql
-- ShiftDeck MVP schema (PostgreSQL 16). Migration 0001.
-- Enumerations are TEXT + CHECK so Rust can map them to String / simple enums without custom SQL types.
-- Business times (shift, slot, availability) are in the organization's local time zone (ORG_TZ);
-- instants are timestamptz.

-- ---------- Accounts & worker records (owner: Part 4) ----------
CREATE TABLE users (
    id             BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    username       TEXT        NOT NULL UNIQUE,
    password_hash  TEXT        NOT NULL,                      -- argon2id, salted (NFR-4.1)
    role           TEXT        NOT NULL CHECK (role IN ('worker','supervisor','manager')),  -- FR-1.3
    active         BOOLEAN     NOT NULL DEFAULT TRUE,          -- FR-1.6
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE workers (
    id               BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id          BIGINT UNIQUE REFERENCES users(id) ON DELETE SET NULL,  -- 0..1 to 0..1 (FR-1.7)
    first_name       TEXT    NOT NULL,
    last_name        TEXT    NOT NULL,
    email            TEXT    NOT NULL,
    badge_id         TEXT    NOT NULL UNIQUE,                  -- FR-1.9.1
    active           BOOLEAN NOT NULL DEFAULT TRUE,            -- FR-1.10
    weekly_hour_cap  INTEGER CHECK (weekly_hour_cap BETWEEN 1 AND 80),  -- NULL = not set (FR-5.3.1)
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE sessions (
    token_hash    TEXT        PRIMARY KEY,                     -- SHA-256 of the cookie value
    user_id       BIGINT      NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_at  TIMESTAMPTZ NOT NULL DEFAULT now()           -- 30-min idle timeout (NFR-4.3)
);

-- ---------- Stations & kiosks (seeded at setup, A4; owner: Part 1, seeded by Part 2) ----------
CREATE TABLE stations (
    id    BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code  TEXT NOT NULL UNIQUE,
    name  TEXT NOT NULL,
    zone  TEXT NOT NULL DEFAULT ''
);

CREATE TABLE kiosks (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    station_id  BIGINT  NOT NULL REFERENCES stations(id),      -- A2: one station per kiosk
    name        TEXT    NOT NULL,
    key_hash    TEXT    NOT NULL UNIQUE,                       -- SHA-256 of the kiosk key (NFR-4.5)
    active      BOOLEAN NOT NULL DEFAULT TRUE
);

-- ---------- Scheduling (owner: Part 2) ----------
CREATE TABLE demand_templates (
    id              BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name            TEXT NOT NULL,
    effective_from  DATE NOT NULL,
    effective_to    DATE NOT NULL,
    created_by      BIGINT REFERENCES users(id),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (effective_to >= effective_from)
);

CREATE TABLE demand_slots (
    id           BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    template_id  BIGINT   NOT NULL REFERENCES demand_templates(id) ON DELETE CASCADE,
    station_id   BIGINT   NOT NULL REFERENCES stations(id),
    weekday      SMALLINT NOT NULL CHECK (weekday BETWEEN 1 AND 7),   -- ISO: 1 = Monday (A6)
    start_time   TIME     NOT NULL,
    end_time     TIME     NOT NULL,
    head_count   INTEGER  NOT NULL CHECK (head_count >= 1),            -- FR-5.1.1
    CHECK (end_time > start_time)                                      -- FR-5.1.2, A5
);

CREATE TABLE schedule_runs (
    id              BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    template_id     BIGINT NOT NULL REFERENCES demand_templates(id),
    week_start      DATE   NOT NULL CHECK (EXTRACT(ISODOW FROM week_start) = 1),  -- FR-5.3.4
    state           TEXT   NOT NULL DEFAULT 'draft' CHECK (state IN ('draft','published')),
    inputs_hash     TEXT   NOT NULL,
    coverage_pct    DOUBLE PRECISION NOT NULL DEFAULT 0,
    unfilled_count  INTEGER NOT NULL DEFAULT 0,
    created_by      BIGINT REFERENCES users(id),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    published_at    TIMESTAMPTZ
);
CREATE UNIQUE INDEX schedule_runs_one_published_per_week ON schedule_runs (week_start) WHERE state = 'published'; -- FR-5.3.5
CREATE UNIQUE INDEX schedule_runs_one_draft_per_week     ON schedule_runs (week_start) WHERE state = 'draft';

-- worker_id NULL = open shift. In a draft run, unfilled head-counts are stored as open rows,
-- so publishing (FR-5.5) only flips the run to 'published'.
CREATE TABLE scheduled_shifts (
    id              BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    run_id          BIGINT NOT NULL REFERENCES schedule_runs(id) ON DELETE CASCADE,
    demand_slot_id  BIGINT REFERENCES demand_slots(id) ON DELETE SET NULL,
    station_id      BIGINT NOT NULL REFERENCES stations(id),
    worker_id       BIGINT REFERENCES workers(id),
    starts_at       TIMESTAMPTZ NOT NULL,
    ends_at         TIMESTAMPTZ NOT NULL,
    state           TEXT NOT NULL DEFAULT 'scheduled'
                    CHECK (state IN ('scheduled','open','missed','superseded','canceled','completed')),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (ends_at > starts_at),
    CHECK ((state = 'open') = (worker_id IS NULL))
);
CREATE INDEX scheduled_shifts_worker_time  ON scheduled_shifts (worker_id, starts_at);
CREATE INDEX scheduled_shifts_run          ON scheduled_shifts (run_id);
CREATE INDEX scheduled_shifts_state_time   ON scheduled_shifts (state, starts_at);

-- ---------- Actual shifts (owner: Part 1) ----------
CREATE TABLE shifts (
    id                  BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    worker_id           BIGINT NOT NULL REFERENCES workers(id),
    station_id          BIGINT NOT NULL REFERENCES stations(id),
    scheduled_shift_id  BIGINT REFERENCES scheduled_shifts(id),   -- NULL = walk-in (FR-2.1.5)
    clock_in            TIMESTAMPTZ NOT NULL,
    clock_out           TIMESTAMPTZ,                              -- NULL = open shift on the floor
    close_kind          TEXT CHECK (close_kind IN ('tap','forced','auto')),
    close_reason        TEXT,                                     -- supervisor's reason (FR-2.3)
    closed_by           BIGINT REFERENCES users(id),
    is_late             BOOLEAN NOT NULL DEFAULT FALSE,           -- FR-2.4
    is_early            BOOLEAN NOT NULL DEFAULT FALSE,
    is_walk_in          BOOLEAN NOT NULL DEFAULT FALSE,
    is_auto_closed      BOOLEAN NOT NULL DEFAULT FALSE,           -- FR-2.5
    is_overtime         BOOLEAN NOT NULL DEFAULT FALSE,           -- FR-2.7 (v1)
    CHECK (clock_out IS NULL OR clock_out >= clock_in),
    CHECK ((clock_out IS NULL) = (close_kind IS NULL))
);
CREATE UNIQUE INDEX shifts_one_open_per_worker ON shifts (worker_id) WHERE clock_out IS NULL;  -- NFR-3.1
CREATE INDEX shifts_worker_clock_in ON shifts (worker_id, clock_in);

-- ---------- Worker self-service (owner: Part 3) ----------
CREATE TABLE availability (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    worker_id   BIGINT   NOT NULL REFERENCES workers(id) ON DELETE CASCADE,
    weekday     SMALLINT NOT NULL CHECK (weekday BETWEEN 1 AND 7),
    start_time  TIME     NOT NULL,
    end_time    TIME     NOT NULL,
    preference  TEXT     NOT NULL CHECK (preference IN ('preferred','available','unavailable')),
    CHECK (end_time > start_time)                                     -- FR-3.6.1
);
CREATE INDEX availability_worker ON availability (worker_id);

CREATE TABLE swap_requests (
    id                     BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    requester_worker_id    BIGINT NOT NULL REFERENCES workers(id),
    counterpart_worker_id  BIGINT NOT NULL REFERENCES workers(id),
    offered_shift_id       BIGINT NOT NULL REFERENCES scheduled_shifts(id),
    wanted_shift_id        BIGINT NOT NULL REFERENCES scheduled_shifts(id),
    state                  TEXT   NOT NULL DEFAULT 'pending'
                           CHECK (state IN ('pending','accepted','declined','approved','denied','canceled','stale')),
    deny_reason            TEXT,
    created_at             TIMESTAMPTZ NOT NULL DEFAULT now(),
    accepted_at            TIMESTAMPTZ,
    decided_at             TIMESTAMPTZ,
    decided_by             BIGINT REFERENCES users(id),
    CHECK (requester_worker_id <> counterpart_worker_id),
    CHECK (offered_shift_id <> wanted_shift_id)
);
CREATE INDEX swap_requests_open ON swap_requests (state) WHERE state IN ('pending','accepted');

-- ---------- Time off (owner: Part 4) ----------
CREATE TABLE time_off_requests (
    id           BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    worker_id    BIGINT NOT NULL REFERENCES workers(id),
    start_date   DATE   NOT NULL,
    end_date     DATE   NOT NULL,
    reason       TEXT   NOT NULL DEFAULT '',
    state        TEXT   NOT NULL DEFAULT 'pending'
                 CHECK (state IN ('pending','approved','denied','canceled')),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    decided_at   TIMESTAMPTZ,
    decided_by   BIGINT REFERENCES users(id),
    CHECK (end_date >= start_date)                                    -- FR-3.4.1
);
CREATE INDEX time_off_worker_state ON time_off_requests (worker_id, state);
```

## 4. API conventions and shared error format

Every endpoint lives under `/api`, speaks JSON in camelCase and returns errors in one shape. This lets the web client show any error with one `ErrorBanner`.

- **Prefix** `/api` (Vite proxies `/api` and `/api/ws` to the API, so there are no CORS problems). The paths in README §7 get the prefix; nothing else changes.
- **Auth:** HttpOnly cookie `sd_session` (`SameSite=Lax`, `Secure` when `APP_ENV=production`). Kiosk calls use the `X-Kiosk-Key` header instead and have no session.
- **Formats:** instants are ISO 8601 UTC (`2026-12-07T14:05:00Z`); dates are `YYYY-MM-DD`; times are `HH:MM` local; weekdays are ISO 1–7 (1 = Monday); IDs are numbers; durations are whole minutes (`durationMinutes`).
- **Role check** (FR-1.4): handlers call `user.require(&[Role::Supervisor])?`. A wrong role returns 403 `NOT_AUTHORIZED` with the message "Not authorized", and the web client shows exactly that text.
- **Linked worker:** worker endpoints use the `CurrentWorker` extractor. An account with no worker record gets 403 `NOT_LINKED`, and Worker Home shows the FR-1.12 message.
- **Time is passed in.** Controllers take `now: DateTime<Utc>` as an argument; handlers pass `Utc::now()`. This makes the black-box and basis-path tests deterministic (late by exactly 5 vs 6 min, open exactly 16 h, and so on).
- **Transactions:** every multi-row change (badge tap, claim, swap approval, time-off approval, publish, regenerate) runs in one `sqlx` transaction (NFR-3.2).

**Error body** (every non-2xx response):

```json
{
  "error": {
    "code": "OVER_HOUR_CAP",
    "message": "This shift would put you over your weekly hour cap of 32 h.",
    "details": { "capHours": 32, "scheduledHours": 30, "shiftHours": 4 }
  }
}
```

`code` is stable and the web client branches on it. `message` is the user-facing text; where the SRS gives the wording, it is used exactly. `details` is optional. In Rust, `AppError { status, code, message, details }` implements `IntoResponse`, with helper constructors (`AppError::not_found("UNKNOWN_BADGE", "Unknown badge")`, `AppError::conflict(…)`). Database errors are logged and returned as a generic 500.

| HTTP | When | Codes |
| --- | --- | --- |
| 400 | Malformed JSON or a missing field | `BAD_REQUEST` |
| 401 | No or expired session; bad kiosk key; wrong login | `UNAUTHENTICATED`, `SESSION_EXPIRED`, `INVALID_CREDENTIALS` ("Invalid username or password", also used for disabled accounts, FR-1.1.2), `INVALID_KIOSK_KEY` |
| 403 | Role or ownership not allowed | `NOT_AUTHORIZED` ("Not authorized"), `NOT_LINKED`, `KIOSK_STATION_MISMATCH`, `NOT_SHIFT_HOLDER`, `NOT_A_PARTY` |
| 404 | Unknown resource | `NOT_FOUND`, `UNKNOWN_BADGE` ("Unknown badge", FR-2.1.1) |
| 409 | The current state forbids it | `OVERLAP`, `OVER_HOUR_CAP`, `ALREADY_CLAIMED`, `SHIFT_NOT_OPEN`, `SHIFT_NOT_SWAPPABLE`, `STATE_CONFLICT`, `RUN_LOCKED`, `WEEK_ALREADY_PUBLISHED`, `USERNAME_TAKEN`, `BADGE_TAKEN`, `WORKER_ALREADY_LINKED` |
| 422 | Input breaks a business rule | `END_BEFORE_START`, `END_NOT_AFTER_START`, `INVALID_SLOT`, `INVALID_WEEK`, `MISSING_INPUTS`, `REASON_REQUIRED`, `VALIDATION` |
| 500 | Anything unexpected | `INTERNAL` |

## 5. API contract (every MVP endpoint)

The 39 endpoints below are the contract. A change needs a PR that edits this section and README §7 and is approved by every part that calls the endpoint. Common errors (401, 403 `NOT_AUTHORIZED`, 400) apply everywhere and are not repeated. **W** = Worker (linked), **S** = Supervisor, **M** = Manager, **Any** = any logged-in user.

### P1 Clock & Roster (Daniel)

| Method + path | Who | Request | Success | Extra errors | Req |
| --- | --- | --- | --- | --- | --- |
| `GET /api/kiosk/me` | Kiosk key | header `X-Kiosk-Key` | `{kioskId, stationId, stationCode, stationName}` | 401 `INVALID_KIOSK_KEY` | NFR-4.5 |
| `POST /api/kiosk/badge-tap` | Kiosk key | header `X-Kiosk-Key`; `{badgeId, stationId}` | 200 `{action, firstName, minutesLate, durationMinutes, shiftId}`; `action` is `"clock_in"` or `"clock_out"`; `minutesLate` set only on a late clock-in, `durationMinutes` only on clock-out (else null) | 401 `INVALID_KIOSK_KEY`; 403 `KIOSK_STATION_MISMATCH`; 404 `UNKNOWN_BADGE` | FR-2.1–2.2, 2.4, 2.5 |
| `GET /api/roster` | S, M | — | `{onFloor: [{shiftId, workerId, firstName, lastName, stationId, stationName, clockIn}], counts: {onFloor, openShiftsUnclaimed, missedToday}}` | — | FR-6.1, 6.2 |
| `POST /api/shifts/:id/force-close` | S | `{reason}` | 200 `{shift}` (closed now, `closeKind: "forced"`) | 409 `SHIFT_NOT_OPEN`; 422 `REASON_REQUIRED` | FR-2.3 |
| `GET /api/timesheets?workerId&from&to` | S, M | query | `{worker: {id, firstName, lastName, badgeId}, shifts: [{id, date, stationName, clockIn, clockOut, durationMinutes, flags}], totalMinutes}`; flags from `late`, `early`, `walk_in`, `auto_closed`, `forced` | 422 `END_BEFORE_START` | FR-6.3 |
| `GET /api/timesheets/export.csv?from&to&workerIds=1,2` | M | query (no `workerIds` = all) | `text/csv`, header row: `worker_name,badge_id,date,station,clock_in,clock_out,duration,flags` | 422 `END_BEFORE_START` | FR-6.4, IR-3.2 |
| `GET /api/ws` | Any | WebSocket upgrade (section 6) | — | 401 | NFR-2.2 |

### P2 Scheduling (Jimmie)

| Method + path | Who | Request | Success | Extra errors | Req |
| --- | --- | --- | --- | --- | --- |
| `GET /api/stations` | Any | — | `[{id, code, name, zone}]` | — | A4 |
| `GET /api/demand-templates` | M | — | `[{id, name, effectiveFrom, effectiveTo, slotCount}]` | — | FR-5.1 |
| `GET /api/demand-templates/:id` | M | — | `{id, name, effectiveFrom, effectiveTo, slots: [{id, stationId, weekday, startTime, endTime, headCount}]}` | 404 | FR-5.1 |
| `POST /api/demand-templates` | M | `{name, effectiveFrom, effectiveTo, slots: [{stationId, weekday, startTime, endTime, headCount}]}` | 201 template | 422 `INVALID_SLOT` (`details.index`, `details.reason`), `END_BEFORE_START` | FR-5.1.1, 5.1.2 |
| `PUT /api/demand-templates/:id` | M | same body; replaces the slots | 200 template | as above | FR-5.1 |
| `POST /api/schedule/runs` | M | `{templateId, weekStart}` | 201 run view (as `GET /runs/:id`); replaces an existing draft | 422 `INVALID_WEEK` (not Monday or outside template dates); 422 `MISSING_INPUTS` (`details.missing: [{workerId, name, missing: ["availability","hourCap"]}]`); 409 `WEEK_ALREADY_PUBLISHED` | FR-5.3–5.3.5 |
| `GET /api/schedule/runs?weekStart` | M | query | `[{id, weekStart, state, coveragePct, unfilledCount}]` | — | FR-5.3.3 |
| `GET /api/schedule/runs/:id` | M | — | `{run: {id, templateId, weekStart, state, coveragePct, unfilledCount}, shifts: [{id, workerId, stationId, startsAt, endsAt, state}], workers: [{id, firstName, lastName, scheduledMinutes, hourCap}]}`; `workerId` null = unfilled | 404 | FR-5.3.3 |
| `PATCH /api/schedule/runs/:runId/shifts/:shiftId` | M | `{workerId}`: a worker ID (drag onto a worker) or null (drag to Unfilled) | 200 run view with recomputed coverage | 409 `RUN_LOCKED`, `OVERLAP`, `OVER_HOUR_CAP` | FR-5.4, 5.5.1 |
| `POST /api/schedule/runs/:id/publish` | M | — | 200 run view (`state: "published"`); emails every worker with a shift | 409 `RUN_LOCKED` | FR-5.5 |

### P3 Worker self-service & swaps (Yaseen)

| Method + path | Who | Request | Success | Extra errors | Req |
| --- | --- | --- | --- | --- | --- |
| `GET /api/me/home` | W | — | `{todayShifts, weekScheduledMinutes, hourCap, openShiftCount, next14Days, pending: {swapsIncoming, swapsOutgoing, timeOff}}` | 403 `NOT_LINKED` | IR-1.13, FR-1.12 |
| `GET /api/me/schedule` | W | — | `[{id, date, startsAt, endsAt, stationId, stationName, state}]` (next 14 days) | 403 `NOT_LINKED` | FR-3.1 |
| `GET /api/schedule/open-shifts` | W | — | `[{id, date, startsAt, endsAt, stationName}]` (published runs, not started) | — | FR-3.2 |
| `POST /api/schedule/open-shifts/:id/claim` | W | — | 200 `{shift}` | 409 `ALREADY_CLAIMED`; 409 `OVERLAP` (`details.conflictingShift`); 409 `OVER_HOUR_CAP` (`details.capHours`) | FR-3.3–3.3.2 |
| `GET /api/me/availability` | W | — | `[{id, weekday, startTime, endTime, preference}]` | — | FR-3.6 |
| `PUT /api/me/availability` | W | `[{weekday, startTime, endTime, preference}]` (replaces all) | 200 list | 422 `END_NOT_AFTER_START` (`details.index`) | FR-3.6.1 |
| `GET /api/swaps/candidates?offeredShiftId` | W | query | coworkers' published, not-started shifts: `[{shiftId, workerId, workerName, startsAt, endsAt, stationName}]` | 403 `NOT_SHIFT_HOLDER` | FR-4.1 |
| `GET /api/swaps` | W, S | W: own; S: `?state=accepted` (the queue) | W: `{outgoing: [swap], incoming: [swap]}`; S: `[swap]`; swap = `{id, state, offered, wanted, requester, counterpart, createdAt, denyReason}` | — | FR-4 |
| `POST /api/swaps` | W | `{offeredShiftId, wantedShiftId}` | 201 swap (`pending`); emails the counterpart | 403 `NOT_SHIFT_HOLDER`; 409 `SHIFT_NOT_SWAPPABLE` (draft or started) | FR-4.1–4.1.3 |
| `PATCH /api/swaps/:id` | W, S | `{action}`, one of `accept`, `decline`, `cancel` (W) or `approve`, `deny` (S) | 200 swap. An `approve` that breaks the cap/overlap rule ends as `denied` with `denyReason` (FR-4.3.1) | 403 `NOT_A_PARTY`; 409 `STATE_CONFLICT` | FR-4.2–4.4 |

### P4 Accounts, platform & time off (Alp)

| Method + path | Who | Request | Success | Extra errors | Req |
| --- | --- | --- | --- | --- | --- |
| `POST /api/auth/login` | public | `{username, password}` | 200 `{user}` (same as `/me`) + `Set-Cookie` | 401 `INVALID_CREDENTIALS` | FR-1.1–1.1.2 |
| `POST /api/auth/logout` | Any | — | 204, cookie cleared | — | FR-1.2 |
| `GET /api/me` | Any | — | `{id, username, role, workerId, worker}`; `worker` = `{firstName, lastName, hourCap}`, both null when not linked | 401 `SESSION_EXPIRED` | FR-1.3, 1.12 |
| `GET /api/accounts` | M | — | `[{id, username, role, active, workerId}]` | — | FR-1.5–1.7 |
| `POST /api/accounts` | M | `{username, password, role}` | 201 account | 409 `USERNAME_TAKEN`; 422 `VALIDATION` | FR-1.5 |
| `PATCH /api/accounts/:id` | M | `{active?, workerId?}` (`workerId: null` unlinks) | 200 account | 409 `WORKER_ALREADY_LINKED` | FR-1.6, 1.7 |
| `GET /api/workers?active` | S, M | query | `[{id, firstName, lastName, email, badgeId, active, hourCap, accountId}]` | — | FR-1.9 |
| `POST /api/workers` | M | `{firstName, lastName, email, badgeId, hourCap}` | 201 worker (active) | 409 `BADGE_TAKEN` | FR-1.9, 1.9.1 |
| `PATCH /api/workers/:id` | M | any of the above + `active` | 200 worker | 409 `BADGE_TAKEN` | FR-1.9, 1.10, 5.2 |
| `GET /api/time-off` | W, S | W: own; S: `?state=pending` | `[{id, workerId, workerName, startDate, endDate, reason, state, createdAt}]` | — | FR-3.4, 3.5 |
| `POST /api/time-off` | W | `{startDate, endDate, reason}` | 201 request (`pending`) | 422 `END_BEFORE_START` | FR-3.4, 3.4.1 |
| `PATCH /api/time-off/:id` | W, S | `{action}`, one of `cancel` (W) or `approve`, `deny` (S) | 200 `{request, reopenedShiftIds}`; emails the worker | 403; 409 `STATE_CONFLICT` | FR-3.5, 3.5.1, 3.8 |
| `POST /api/sim/tick` | dev only | `{count?}` | 200 `{taps: [...]}` | 404 unless `SIM_ENABLED=true` and not production | C3, F 7.4 |

**Designed, not built (Tier C):** `POST /api/accounts/:id/reset-password` (FR-1.8, v1) and `GET /api/me/schedule.ics` (FR-3.7, v1).

## 6. Realtime channels

One WebSocket per browser tab (`GET /api/ws`, session cookie required) carries the four README rooms. Events only tell screens to refresh; every notification a person must act on is still an email (IR-3.1).

- **Client → server:** `{"type":"subscribe","room":"floor:global"}` and `{"type":"unsubscribe","room":"…"}`. The server checks the room against the session's role and user ID (F 6.2). A refused join gets `{"type":"error","code":"NOT_AUTHORIZED"}`.
- **Server → client:** `{"room":"floor:global","type":"shift.clocked_in","data":{…}}`.
- **Server side:** `state.hub.publish(Room::FloorGlobal, Event::new("shift.clocked_in", json))`. Publish is called **after** the transaction commits; if nobody is listening it is a no-op.
- **Web side:** `useRoom("floor:global", (event) => refetch())` from `api/realtime.js`. It reconnects with back-off and re-subscribes, so a dropped socket never needs a page reload.

| Room | Who may join | Events (`type`: data) | Published by | Consumers |
| --- | --- | --- | --- | --- |
| `floor:global` | Any logged-in user | `shift.clocked_in`: `{shiftId, workerId, firstName, lastName, stationId, stationName, clockIn}` · `shift.clocked_out`: `{shiftId, workerId, closeKind}` · `roster.counts_changed`: `{}` | P1 (badge tap, force close, jobs) | Live Roster (NFR-2.2, under 2 s) |
| `schedule` | Any logged-in user | `run.generated`, `run.updated`, `run.published`: `{runId, weekStart}` · `open_shift.claimed`: `{shiftId}` · `shifts.reassigned`: `{shiftIds}` | P2 (generate, drag, publish); P3 (claim, swap approval); P4 (time-off approval) | Schedule Builder, Open Shifts, Live Roster counts |
| `user:<userId>` | Only that user | `swap.updated`: `{swapId}` · `time_off.updated`: `{requestId}` · `schedule.changed`: `{}` | P3, P4 | Swap Inbox, Time Off, Worker Home, My Schedule |
| `role:supervisor` | Supervisor (and Manager) | `queue.changed`: `{kind: "swap" or "time_off", id}` | P3 (swap accepted), P4 (time-off submitted or canceled) | Supervisor Queue |

The hub is about 80 lines: a `HashMap<String, broadcast::Sender<String>>` behind a `Mutex`, created lazily per room. One API process is enough for the MVP. A multi-instance deployment would swap in Postgres `LISTEN/NOTIFY` behind the same `publish` call (Tier C, designed only).

## 7. The four parts

Each part is sized at about 22–23 half-days of full-MVP work. The formal Step 3 tests (P1, P2) count as work, so P3 and P4 carry more features. With 3.5 days left, each owner builds **Tier A first**, merges it, and only then starts Tier B.

### P1 Clock & Roster — Daniel

- **Foundation (Fri a.m.):** WebSocket hub + `GET /api/ws` + `useRoom` hook (section 6).
- **Requirements:** FR-2.1–2.5 (incl. 2.1.1–2.1.8, 2.2.1–2.2.2, 2.4.1), FR-6.1–6.4, NFR-1.2, 2.1, 2.2, 3.1, 4.5. **Use cases:** UC-02, 03, 04, 05, 14, 15, 20, 21.
- **Screens:** Clock Kiosk (IR-1.1), Live Roster (IR-1.7), Timesheets (IR-1.8).
- **Tables:** `shifts`, `kiosks`, `stations` (read). **Entities:** Shift, Station, Kiosk, LiveRoster, TimeSheet; adds `Worker::find_active_by_badge` and `ScheduledShift::find_matching` (read-only queries, reviewed by P4 and P2).
- **Controllers:** `ClockController::handle_badge_tap(tx, kiosk, badge_id, station_id, now)`, private `clock_in`, `clock_out`, `auto_close`, `compute_minutes_late`; `force_close(shift_id, reason, by, now)`; `auto_close_stale(now)` and `mark_missed(now)` for the jobs. `RosterController::get_roster(now)`. `TimesheetController::get_timesheet(worker, from, to)`, `export_csv(from, to, workers)`.
- **Badge tap logic** (matches sequence diagrams 7.1–7.2): (1) the kiosk's station ≠ `stationId` → 403; (2) no active worker with that badge → 404 "Unknown badge"; (3) an open shift opened ≤ 16 h ago → **clock out**: close it now, set early if linked and more than 5 min before the scheduled end, mark the scheduled shift `completed`; (4) an open shift older than 16 h → auto-close it (clock-in + 8 h, `is_auto_closed`), then (5) **clock in**: link the worker's scheduled shift at this station whose window \[start − 15 min, end\] contains now, in state `scheduled` or `missed` (a missed one goes back to `scheduled`). Late if more than 5 min after start; `minutesLate` shown when ≥ 1. No match = walk-in. All in one transaction; publish to `floor:global` after commit.
- **Kiosk page:** reads `?key=` once into `localStorage`, calls `/api/kiosk/me` for the station. A hidden input stays focused for the USB reader (IR-2.1). States: prompt → message for 5 s → prompt. The 60-s repeat guard lives in `isRepeatTap` (FR-2.1.7), and a new badge interrupts a message (FR-2.1.8). No buttons.
- **Tier A:** badge tap end to end + kiosk page, Live Roster with WebSocket push and counts, force clock-out, black-box + basis-path tests run and documented.
- **Tier B:** jobs (nightly auto-close, every-minute missed marker; until then the missed count is computed in the roster query), Timesheets + CSV export.
- **Tier C:** FR-2.6 reassign station, FR-2.7 overtime (v1).

### P2 Scheduling — Jimmie

- **Foundation (Fri a.m.):** `0001_init.sql` (section 3, copy as is), `bin/seed.rs` with the seed data in section 3, `GET /api/stations`, and the shared rule helpers `ScheduledShift::find_overlap` and `ScheduledShift::scheduled_minutes_in_week` (section 8).
- **Requirements:** FR-5.1–5.1.2, 5.3–5.5.1, NFR-2.3. **Use cases:** UC-16, 17, 18, 19.
- **Screens:** Schedule Builder (IR-1.6): template picker + editor, week picker, Generate, coverage % + unfilled list in amber, grid of workers × days with drag-and-drop (including an Unfilled lane), Publish with confirm.
- **Tables:** `demand_templates`, `demand_slots`, `schedule_runs`, `scheduled_shifts`. **Entities:** DemandTemplate (+ DemandSlot), ScheduleRun, ScheduledShift.
- **Controllers:** `ScheduleController::save_template`, `generate_draft(template_id, week_start, by, now)`, `reassign(run, shift, worker)`, `publish(run, by, now)`; `ScheduleRun::compute_coverage()`; `DemandTemplate::covers(week_start)`. **Generator:** `generator::generate(input) -> Result<Output, MissingInputs>` is a **pure function** with no database access: easy to unit-test and to basis-path-test.
- **Generator rules (FR-5.3.2):** first, if any active worker lacks availability or an hour cap, return the missing list (FR-5.3.1). Then expand the slots into head-count units, sorted by start time, then station code. For each unit, the candidates are active workers with an `available` or `preferred` window that contains the unit, no approved time off that day, no overlap with shifts already assigned, and scheduled + unit hours ≤ cap. Pick `preferred` first, then the fewest scheduled minutes, then the lowest ID (deterministic, so FR-5.6 comes for free). No candidate = an open row. 50 workers × one week is well under 1 s (NFR-2.3).
- **Publish:** in one transaction, set `state = 'published'` + `published_at`. The run's open rows become claimable. Email every worker who holds a shift (one email each, via `EmailNotifier`) and publish `run.published` to `schedule`.
- **Tier A:** schema + seed, generator + all validations, draft view with coverage and unfilled list, drag reassign, publish + emails, basis-path tests run and documented.
- **Tier B:** template create/edit UI (the seed template covers the demo).
- **Tier C:** FR-5.6 determinism test, FR-5.7 heat-map (v1), NFR-3.3 supersede (v1).

### P3 Worker self-service & swaps — Yaseen

- **Foundation (Fri a.m.):** web skeleton: Vite app, `routes.jsx` with all 14 pages stubbed, `Layout` with role menus (Worker: Home, My Schedule, Open Shifts, Swap Inbox, Time Off, Availability; Supervisor: Queue, Live Roster, Timesheets; Manager: Schedule Builder, Live Roster, Timesheets, User Admin), `api/client.js`, `AuthContext` + `RequireRole` (against P4's `/api/me`), `ErrorBanner`, base CSS at 360 px.
- **Requirements:** FR-3.1–3.3.2, 3.6, 3.6.1, FR-4.1–4.5, FR-1.12, NFR-1.1, 1.3, 3.2. **Use cases:** UC-06, 07, 08, 09, 10, 13.
- **Screens:** Worker Home (IR-1.13), My Schedule (IR-1.2, with "Request swap"), Open Shifts (IR-1.3), Availability (IR-1.11), Swap Inbox (IR-1.4), Supervisor Queue page (IR-1.5) with the swap panel; it embeds P4's `TimeOffApprovalPanel`.
- **Tables:** `availability`, `swap_requests`; updates `scheduled_shifts.worker_id/state` through P2's entity functions. **Entities:** Availability, SwapRequest.
- **Controllers:** `ShiftClaimController::my_schedule`, `open_shifts`, `claim(worker, shift, now)`; `AvailabilityController::get`, `replace`; `SwapController::request`, `accept`, `decline`, `cancel`, `approve`, `deny`, `mark_stale_for_shifts(tx, shift_ids)`.
- **Swap rules:** a request needs both shifts published, not started, and held by requester and counterpart (FR-4.1.1–4.1.2). Approve re-checks the cap **and** overlap for both workers after the swap (FR-4.3.1); if it passes, swap both `worker_id`s in one transaction (NFR-3.2) and mark any other open request on either shift `stale`. Emails go to the counterpart on request; the requester on decline; both on approve, deny and stale.
- **Tier A:** web skeleton, Worker Home, My Schedule, Open Shifts + claim, swap request → accept → approve with Swap Inbox and the queue page.
- **Tier B:** Availability page (the seed provides availability), decline/cancel/stale polish, Vitest page tests.
- **Tier C:** FR-3.7 ICS export (v1).

### P4 Accounts, platform & time off — Alp

- **Foundation (Thu night–Fri a.m., first to merge):** Cargo project + Axum skeleton (`main.rs`, `lib.rs`, `config.rs`, `state.rs`, `error.rs`, `boundary/http/mod.rs` with every route module stubbed), `docker-compose.yml`, `Dockerfile`, `.github/workflows/ci.yml`, PR template, README §8 (running locally; §2, §5 and §7 come in Daniel's docs PR); then sessions + `CurrentUser`/`CurrentWorker`/`require` extractors + login/logout/me; then `EmailNotifier` (a logging stub first, lettre by Fri evening).
- **Requirements:** FR-1.1–1.7, 1.9–1.10, 1.12 (server side), FR-3.4, 3.4.1, 3.5, 3.5.1, 3.8, FR-5.2, NFR-4.1–4.4, 5.1, 5.2, IR-3.1, C3. **Use cases:** UC-01, 11, 12, 22, 23.
- **Screens:** Log In (IR-1.10), User Admin (IR-1.9: accounts list with create, disable, link; worker records with add, edit, active/inactive and hour cap), Time Off (IR-1.12), `TimeOffApprovalPanel` inside the Supervisor Queue.
- **Tables:** `users`, `workers`, `sessions`, `time_off_requests`. **Entities:** Employee, Worker, TimeOffRequest.
- **Controllers:** `AuthController::login`, `logout`, `current_user` (+ idle-timeout check); `AccountController::create_account`, `set_account_active`, `link_worker`, `create_worker`, `update_worker`; `TimeOffController::submit`, `cancel`, `approve`, `deny`.
- **Time-off approval (FR-3.5.1):** in one transaction, set `approved`, unassign every scheduled shift of that worker in a published run that overlaps the dates (`worker_id = NULL`, `state = 'open'`), call `SwapController::mark_stale_for_shifts` for those shifts (FR-4.5), commit, email the worker, publish `shifts.reassigned` to `schedule` and `queue.changed` to `role:supervisor`.
- **Tier A:** foundation, login/logout/session timeout, User Admin (create account, disable, worker record CRUD with badge check, link, hour cap), EmailNotifier with Mailpit, time off end to end with the queue panel.
- **Tier B:** simulator (`/api/sim/tick` + `apps/simulator` loop) to keep the roster busy in the demo.
- **Tier C:** FR-1.8 password reset, FR-1.11 change password (v1), production TLS proxy (NFR-4.2: document a Caddy reverse proxy in README).

## 8. Cross-part interfaces

These eight functions are the only places one part calls into another. Each owner merges a **stub with the final signature** by Friday 12:00, so callers can build against it right away; the real body follows in their Tier A.

| Interface | Owner | Signature (Rust unless noted) | Called by | Stub by |
| --- | --- | --- | --- | --- |
| Current user / role check | P4 | `CurrentUser { user_id, role, worker_id }` extractor; `user.require(&[Role::…]) -> Result<(), AppError>`; `CurrentWorker` extractor (403 `NOT_LINKED`) | every handler | Fri 12:00 |
| Email | P4 | `state.mailer.send(Email { to, subject, body })`: non-blocking, never fails the request | P2 publish, P3 swaps, P4 time off | Fri 12:00 (logging stub) |
| Realtime publish | P1 | `state.hub.publish(Room, Event)`: no-op when nobody listens | P1, P2, P3, P4 | Fri 12:00 (no-op stub) |
| Realtime subscribe (web) | P1 | `useRoom(room, onEvent)` in `api/realtime.js` | Roster, Builder, Open Shifts, Swap Inbox, Queue, Time Off | Fri 12:00 |
| Overlap check | P2 | `ScheduledShift::find_overlap(tx, worker_id, starts_at, ends_at, exclude_ids) -> Option<ScheduledShift>` | generator input, drag reassign, claim, swap approval | Fri 12:00 |
| Hour-cap check | P2 | `ScheduledShift::scheduled_minutes_in_week(tx, worker_id, week_start, exclude_ids) -> i64`; cap from `Worker.weekly_hour_cap` | same as above | Fri 12:00 |
| Mark swaps stale | P3 | `SwapController::mark_stale_for_shifts(tx, &[shift_id]) -> Result<Vec<SwapId>>` | P4 time-off approval; P3 swap approval | Fri 12:00 (`Ok(vec![])`) |
| API client (web) | P3 | `api.get/post/put/patch(path, body)` → JSON or throws `ApiError {status, code, message, details}`; `useAuth()` → `{user, login, logout}` | every page | Fri 12:00 |

**Shared-file rule.** `boundary/http/mod.rs`, `routes.jsx`, `Layout.jsx` and `Cargo.toml` take additive edits only (one line per route or dependency) and are reviewed by their owner (P4 for Rust files, P3 for web files). Entity files belong to their table's owner; another part may add a read-only query function in a PR that the owner reviews.

## 9. Build order and milestones

The foundation is merged by **Friday 12:00**, every Tier A feature by **Saturday 18:00**, and the demo is recorded **Sunday 18:00**, leaving Monday as buffer before the deadline.

| Phase / milestone | When (Detroit time) |
| --- | --- |
| Foundation, all 4 in parallel | Thu 20:00 → Fri 12:00 |
| **M0** Foundation merged | Fri 12:00 |
| **M1** Auth, email, hub live | Fri 18:00 |
| Tier A features | Fri 12:00 → Sat 18:00 |
| **M2** Demo path on main | Sat 18:00 |
| Tier B, only after Tier A | Sat 18:00 → Sun 12:00 |
| **M3** Code freeze | Sun 12:00 |
| Tests, docs, rehearsal | Sun 12:00 → Sun 18:00 |
| **M4** Demo recorded | Sun 18:00 |
| Report assembly, buffer | Sun 18:00 → Mon 09:00 |
| **M5** Submit | Mon Dec 7 |

Times are targets in Detroit time. Exit criteria for each milestone:

1. **Tonight, Thu Dec 3:** everyone reads this doc and says OK in the group chat by 22:00. Alp protects `main`, gives Yaseen push access and starts `chore/p4-skeleton`. Daniel opens `docs/architecture-plan` (this plan as `docs/ARCHITECTURE.md`, README §2 stack, §5 layout, §7 `/api` prefix, TRACEABILITY Author + Status columns).
2. **M0 Foundation merged, Fri 12:00:** `docker compose up` starts db, api, web and Mailpit, and CI is green (P4). `0001_init.sql` + seed run (P2). The web skeleton shows all 14 stub routes behind login (P3). Hub + `useRoom` work (P1). Every stub in section 8 is merged.
3. **M1 Auth, email, hub live, Fri 18:00:** real login/logout/`/me` with the 30-min timeout, `EmailNotifier` delivering to Mailpit, and each part's first real endpoint merged.
4. **M2 Demo path on main, Sat 18:00:** all Tier A merged. The full demo script (section 11) runs on a fresh `docker compose up` + seed. 30-minute team dry run on a call.
5. **M3 Code freeze, Sun 12:00:** no more Tier B merges; bug fixes only. Tag `v0.3-demo`.
6. **M4 Demo recorded, Sun 18:00:** rehearsal at 15:00, then record. Test docs, results and TRACEABILITY rows complete.
7. **M5 Submit, Mon Dec 7:** each owner's report section by Sunday 22:00; Daniel assembles; final read Monday morning; submit. **Check the exact submission time.** If it is early Monday, nothing moves except the final read.

## 10. Branch and PR rules

Everything reaches `main` through a pull request with one teammate's approval and green CI. With a 3.5-day deadline, reviews are fast and PRs are small.

1. **Protect `main`** (Alp, Thu night): require a PR, 1 approval and the CI checks `rust` and `web`; no direct pushes. **Squash merge** only, so each PR is one commit authored by the PR's owner.
2. **Branch names:** `chore/p4-skeleton`, `feat/p1-badge-tap`, `fix/p3-claim-overlap`, `docs/p2-basis-path`, `test/p1-clock-blackbox`. Always `<type>/<part>-<topic>`, branched from an up-to-date `main`.
3. **Before opening a PR:** `git pull --rebase origin main`, then `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`, `npm run lint`, `npm test`.
4. **PR description** (template in `.github/pull_request_template.md`): Part · Implements FR-x / UC-y · Endpoints · Screens · Tests added · TRACEABILITY rows updated · screenshots for UI changes.
5. **Review within 2 hours** while the team is awake. Any teammate may approve. A cross-part interface change (section 8) or an API contract change (section 5) needs the caller's approval.
6. **Stay in your lane:** edit only your part's files plus additive lines in shared files (section 8). Need a change in someone else's file? Ask them, or open the PR and request their review.
7. **Each author commits their own work.** That is how GitHub, the TRACEABILITY Author column and the report's author list stay consistent (Step 3 brief 3.4.2).
8. **Housekeeping:** no bot or AI-generated commits on `main`; image optimizers and similar apps stay uninstalled. Alp gives Yaseen push access tonight.

## 11. Step 3 deliverables, tests, authors and demo

Every Step 3 deliverable has one owner and a fixed place in the repo, so the SDLC report on Sunday is assembly, not writing from scratch.

| Deliverable (brief §) | Owner | Where | Done when |
| --- | --- | --- | --- |
| Working prototype + source (4) | all | `main`, tag `v0.3-demo` | Tier A merged, `docker compose up` + seed runs the demo |
| Classes and key methods documented (3.1.3) | each owner | rustdoc `///` on every control class and public method; JSDoc on each page; first line names the author | `cargo doc` builds without warnings |
| Black-box tests, EC + BVA, one control class (3.2.1) | Daniel | `docs/testing/clock-controller-blackbox.md` + `apps/api/tests/p1_clock_blackbox.rs` | Table filled with Test · Input · Expected · Actual |
| Basis-path tests, two methods (3.2.2) | Daniel (`handle_badge_tap`), Jimmie (`generator::generate`) | `docs/testing/basis-path-*.md` (flow graph, V(G), paths) + `tests/p1_clock_basis_path.rs`, unit tests in `generator.rs` | One test per independent path, results recorded |
| Test results (3.2.4) | each owner | `cargo test` output pasted into each test doc; CI run link | All green, or failures explained |
| Traceability req → design → code → tests (3.4.1) | each owner, for their rows | `docs/TRACEABILITY.md` gains **Author** and **Status** (Implemented / Designed only) columns | Every MVP row has Code, Tests, Author, Status |
| Authors on every work product (3.4.2) | Daniel assembles | report table "Work product → author" built from TRACEABILITY + file headers + git history | Sunday evening |
| Recorded 15-minute demo (3.3) | all, Daniel records | script below | Recorded Sunday 18:00 |
| SDLC report (4) | Daniel assembles; each owner writes their part's implementation + test section | report Section 10+ | Mon morning |

**Black-box test design for `ClockController.handleBadgeTap()` (Daniel).** The tests run through the real endpoint with the time passed in. Equivalence classes and boundaries:

- Kiosk key: valid · missing · wrong (401). Station: matches the kiosk · different (403).
- Badge: active worker · unknown · inactive worker (both 404 "Unknown badge").
- Open shift age: none · 1 min · **exactly 16 h** (clock out) · **16 h + 1 s** (auto-close, then clock in).
- Clock-in vs scheduled start: **−16 min** (walk-in) · **−15 min** (linked, on time) · **+5 min** (linked, not late, `minutesLate` 5) · **+6 min** (late) · **at end** (linked) · **end + 1 min** (walk-in).
- Clock-out vs scheduled end: **−6 min** (early) · **−5 min** (not early).
- Pick inputs so one test covers one valid class of several inputs at once (the brief's 3.2.3 asks for a minimum set). Expect about 14 tests, IDs `BB-01` …

**Basis-path design.** `handle_badge_tap` keeps only the top-level decisions, with the details in private helpers that the black-box tests cover. That gives 4 decisions, **V(G) = 5**, and five paths: station mismatch → 403 · unknown badge → 404 · no open shift → clock in · open ≤ 16 h → clock out · open > 16 h → auto-close + clock in (`BP-C-01` … `05`). For `generator::generate`, Jimmie draws the flow graph from the final code and computes V(G). Expected paths: missing inputs · no demand units · a unit filled by a preferred worker · filled by an available-only worker · a candidate rejected by each filter (no window, time off, overlap, cap) · a unit left unfilled (`BP-G-01` …).

**Author markers.** First line of every source file: `//! Author: Daniel Skliarov (P1 Clock & Roster)` in Rust, `/** @author Daniel Skliarov (P1) */` in JS. Test docs and TRACEABILITY rows name the author too.

**Demo script (15 min, every end-user role).** Two browser windows: the kiosk on the left, the Live Roster on the right, with Mailpit open in a tab.

1. **0:00–1:00 Opening** (Alp): the problem, the 3 roles, the architecture diagram (EBC folders, Rust + React + Postgres, WebSocket).
2. **1:00–4:00 Worker at the kiosk** (Daniel): tap in 7 min late → "Welcome, Ana — 7 min late"; the roster updates in under 2 s; repeat tap → same message, nothing recorded; unknown badge; tap out → duration.
3. **4:00–7:00 Worker on the web** (Yaseen): log in as `worker1`, Worker Home, claim an open shift (then show the over-cap rejection), request a swap; `worker2` accepts; show the unlinked-account message.
4. **7:00–9:30 Supervisor** (Yaseen + Alp + Daniel): approve the swap in the queue (email in Mailpit), approve a time-off request → its shift turns into an open shift, force a clock-out on the roster with a reason.
5. **9:30–13:00 Manager** (Jimmie + Alp + Daniel): generate next week, show coverage and unfilled slots, drag a shift, publish → emails; User Admin: add a worker, link an account, set an hour cap; export a timesheet CSV.
6. **13:00–15:00 Engineering** (Jimmie): CI run, the black-box and basis-path test results, the traceability matrix, one `docker compose up`.
