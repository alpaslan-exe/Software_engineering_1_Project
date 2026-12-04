# ShiftDeck — Employee Clock-In / Clock-Out & Scheduling

> **CIS 375 — Software Engineering I — Final Project**
> A focused web app for employee time-tracking: workers punch in and out, see their own schedule, trade shifts, and request time-off; managers build the weekly schedule from a demand template and watch who is on the floor in real time.

[![Rust](https://img.shields.io/badge/Backend-Rust-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![JavaScript](https://img.shields.io/badge/Frontend-JavaScript-F7DF1E?logo=javascript&logoColor=black)](https://developer.mozilla.org/docs/Web/JavaScript)
[![PostgreSQL](https://img.shields.io/badge/PostgreSQL-16-4169E1?logo=postgresql&logoColor=white)](https://www.postgresql.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](#11-license)

---

## 1. Problem

Even small shops run time-tracking on an index card, a spreadsheet, and a group chat. The result: forgotten clock-outs, missed shift coverage, swap requests buried in DMs, and a payroll run that takes a full day to reconcile. ShiftDeck replaces the index card and the group chat with one web app:

- **Workers** punch in and out, see their upcoming schedule, pick up open shifts, trade shifts with a coworker, and request time-off.
- **Managers** build a weekly schedule from a reusable demand template, review coverage before publishing, and watch a live roster of who is currently clocked in.

The original pitch was broader (maintenance + machinery + live feeds); after review the team scoped the project down to the clock-in / clock-out slice.


## 2. Stack

Decided in the architecture phase (Dec 3, 2026). Full reasoning in [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md) §1.

| Layer | Tech |
|---|---|
| Backend | **Rust** — **Axum 0.7** on tokio; **SQLx 0.8** with runtime queries (`query_as`, no `query!` macros); argon2; chrono + chrono-tz |
| Frontend | **JavaScript** — **React 18 + Vite**, React Router 6, plain CSS (mobile-first, 360 px) |
| Realtime | Axum WebSocket at `/api/ws` + an in-process hub with four rooms (NFR-2.2) |
| Database | **PostgreSQL 16** with versioned SQL migrations (`apps/api/migrations/`) |
| Auth | Session cookie `sd_session` backed by a `sessions` table, argon2id password hashes (NFR-4.1), three roles (manager / supervisor / worker), 30-minute idle timeout (NFR-4.3) |
| Email | **lettre** over SMTP; **Mailpit** in Docker Compose for development (IR-3.1) |
| Tests | `cargo test` + `#[sqlx::test]`; **Vitest** + Testing Library |
| Lint | `cargo fmt --check`, `cargo clippy -- -D warnings`, ESLint |
| Simulator | Dev-only `POST /api/sim/tick` + `apps/simulator` loop (C3: disabled in production) |
| Dev / CI | Docker Compose (NFR-5.1), GitHub Actions running lint + tests on every push and pull request (NFR-5.2) |

Constraint C2 (REQUIREMENTS §1.4): Rust for the server, PostgreSQL 16 for storage, JavaScript for the web client.

## 3. Architecture at a Glance

```
┌──────────────────┐     HTTPS/REST + WebSocket    ┌────────────────────┐
│   Web client     │ ────────────────────────────► │   Rust API         │
│   (JavaScript)   │ ◄──── realtime events ─────── │  + realtime hub    │
└──────────────────┘                               └─────────┬──────────┘
                                                             │ SQL
                                                             │
┌──────────────────┐                               ┌─────────▼──────────┐
│  Simulator       │ ─── POST /sim/tick ─────────► │   PostgreSQL 16    │
│  (demo only)     │                               │  (shiftdeck)       │
└──────────────────┘                               └────────────────────┘
```

Architecture, database schema, API contract and the team's implementation plan in [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md). Requirements specification in [`docs/REQUIREMENTS.md`](./docs/REQUIREMENTS.md). Full feature matrix in [`docs/FEATURES.md`](./docs/FEATURES.md). UI mockups in [`docs/MOCKUPS.md`](./docs/MOCKUPS.md). Requirement → design → code → test tracking in [`docs/TRACEABILITY.md`](./docs/TRACEABILITY.md).

> **Source of truth.** The Step 1–2 report is the master copy of the requirements and design. Everything in `docs/` mirrors it. If you change a requirement or diagram, change the report and the repo together in the same pull request.

## 4. UML

All diagrams, with sources and re-render instructions: [`docs/uml/`](./docs/uml).

- Use case diagram + descriptions (UC-01 … UC-23) — [`docs/uml/use-cases.md`](./docs/uml/use-cases.md)
- Sequence diagrams — [clock in](./docs/uml/img/sequence-clock-in.svg), [clock out](./docs/uml/img/sequence-clock-out.svg)
- Class diagram — [`docs/uml/img/class-diagram.svg`](./docs/uml/img/class-diagram.svg)
- Dialog maps — [kiosk](./docs/uml/img/dialog-map-kiosk.svg), [web application](./docs/uml/img/dialog-map-web.svg)

## 5. Repository Layout

Code is organized by the stereotypes of the design class model (entity / boundary / control, report 8.1 and Step 3 brief 3.1.2). Each file is named after its design class, so the traceability matrix can point at file paths. Owners of each file: [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md) §2.

```
.
├── apps/
│   ├── api/                    # Rust API server (one crate)
│   │   ├── migrations/         # 0001_init.sql = whole MVP schema; later changes = new files
│   │   ├── src/
│   │   │   ├── main.rs  lib.rs  config.rs  state.rs  error.rs
│   │   │   ├── boundary/       # «boundary»: http/ handlers, realtime.rs (WebSocket), email_notifier.rs
│   │   │   ├── control/        # «control»: one file per control class (clock_controller.rs, …) + generator.rs
│   │   │   ├── entity/         # «entity»: one file per entity (shift.rs, worker.rs, …) with its SQL
│   │   │   ├── jobs.rs         # nightly auto-close (FR-2.5), missed-shift marker (FR-2.4.1)
│   │   │   └── bin/seed.rs     # dev seed data (refuses to run in production)
│   │   └── tests/              # integration tests, one file per part
│   ├── web/                    # JavaScript SPA (React + Vite)
│   │   └── src/
│   │       ├── pages/          # «boundary»: one page per screen in REQUIREMENTS §4.1:
│   │       │                   #   ClockKiosk, LogIn, WorkerHome, MySchedule,
│   │       │                   #   OpenShifts, SwapInbox, TimeOff, Availability,
│   │       │                   #   SupervisorQueue, ScheduleBuilder, LiveRoster,
│   │       │                   #   Timesheets, UserAdmin
│   │       ├── components/  auth/  styles/
│   │       └── api/            # client.js (REST wrapper) + realtime.js (useRoom hook)
│   └── simulator/              # synthetic clock events for the demo (dev only)
├── docs/
│   ├── ARCHITECTURE.md         # architecture + implementation plan (Step 3)
│   ├── REQUIREMENTS.md
│   ├── FEATURES.md
│   ├── MOCKUPS.md              # + mockups/ (screen images)
│   ├── TRACEABILITY.md
│   ├── testing/                # Step 3 test cases and results
│   └── uml/                    # src/ (diagram sources) + img/ (SVG, PNG)
├── docker-compose.yml          # (added in the project setup PR)
└── README.md
```

## 6. Data Model (short form)

| Table | Purpose |
|---|---|
| `users` | account record; `role` ∈ {manager, supervisor, worker}; `active` |
| `workers` | worker record created by a manager (name, email, badge ID, active, weekly hour cap); optional unique FK → `users` (0..1 to 0..1) |
| `stations` | physical location the worker is punching into; loaded at setup (A4) |
| `kiosks` | one row per kiosk: station + hashed kiosk key (NFR-4.5) |
| `shifts` | **actual** clock-in/clock-out rows (one per punch pair) |
| `demand_templates` + `demand_slots` | manager-authored demand (station × day-of-week × hour → head-count) |
| `availability` | worker's declared preferred / available / unavailable windows |
| `time_off_requests` | PTO rows with approval chain |
| `schedule_runs` | one row per generation; inputs hash + coverage metrics |
| `scheduled_shifts` | **planned** shifts (`scheduled`/`open`/`missed`/`superseded`/`canceled`/`completed`); `worker_id` null = open shift |
| `swap_requests` | two-slot trade proposals with counterpart + supervisor approval |

> **Planned vs. actual.** `scheduled_shifts` is the schedule a manager publishes; `shifts` is what actually happened on the floor. Clock-in resolves a worker to a `scheduled_shift` when one exists for that window, which is how late / early / missed can be flagged.

## 7. API Surface (selected)

Every path below is served under the **`/api`** prefix (for example `POST /api/kiosk/badge-tap`). The full contract for every MVP endpoint, with request and response bodies, error codes and the shared error format, is in [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md) §4–§5. That file wins if the two ever disagree.

| Method | Path | Notes |
|---|---|---|
| `POST` | `/auth/login` | session cookie |
| `POST` | `/auth/logout` | |
| `GET`  | `/me` | current user + role |
| `GET`  | `/workers` / `/workers/:id` | roster |
| `POST` | `/kiosk/badge-tap` | body: `{ badgeId, stationId }`, plus the kiosk key in a header (NFR-4.5). One endpoint for both directions (FR-2.1.2): clocks the worker **out** if they have an open shift opened 16 h ago or less, **in** otherwise (an older open shift is auto-closed first). Returns `{ action: "clock_in" \| "clock_out", firstName, minutesLate?, duration? }`; unknown badge → `404` with `"Unknown badge"`. Implemented by `ClockController.handleBadgeTap()`. |
| `POST` | `/shifts/:id/force-close` | supervisor only; body: `{ reason }` (FR-2.3) |
| `GET`  | `/shifts?from&to&workerId=` | timesheet query |
| `GET`  | `/me/schedule` | worker's own shifts for the next 14 days |
| `GET`  | `/schedule/open-shifts` | open-shift marketplace |
| `POST` | `/schedule/open-shifts/:id/claim` | worker claims an open slot |
| `POST` | `/swaps` | open a swap request |
| `PATCH`| `/swaps/:id` | counterpart decision / supervisor approval / cancel |
| `GET`  | `/availability` / `POST` `/availability` | worker availability intake |
| `POST` | `/time-off` / `PATCH` `/time-off/:id` | request + approval |
| `POST` | `/demand-templates` | manager builds a demand template |
| `POST` | `/schedule/runs` | kick off a generation (body: `templateId`, `weekStart`) |
| `GET`  | `/schedule/runs/:id` | preview coverage + unfilled list |
| `POST` | `/schedule/runs/:id/publish` | lock + notify |
| `POST` | `/sim/tick` | **dev-only** simulator trigger |

### Realtime channels

| Room | Payload | Consumers |
|---|---|---|
| `floor:global` | roster-change banners | all |
| `schedule` | schedule run published, open-shift claimed, slot superseded | schedule editor |
| `user:<id>` | refresh Swap Inbox / Time Off status (the notification itself is an email, IR-3.1) | logged-in worker |
| `role:supervisor` | swaps + time-off requests pending supervisor approval | supervisor queue |

## 8. Running Locally

You need Docker. One command starts the database, the API, the web client and a test mail server (NFR-5.1):

```bash
docker compose up --build
```

| Service | URL | Notes |
|---|---|---|
| Web client | http://localhost:5173 | Vite dev server; proxies `/api` and `/api/ws` to the API |
| API | http://localhost:3000/api | Rust (Axum); runs migrations on start-up |
| Mailpit | http://localhost:8025 | Every email the system sends lands here (IR-3.1) |
| PostgreSQL 16 | `localhost:5432`, db/user/password `shiftdeck` | Bound to 127.0.0.1 only (NFR-4.4) |

Load the demo data once the stack is up (dev only; the seed refuses to run when `APP_ENV=production`):

```bash
docker compose exec api seed
```

Seed accounts (password = username, dev only):

| Role | Username | Password |
|---|---|---|
| Manager | `manager` | `manager` |
| Supervisor | `super` | `super` |
| Worker | `worker1` … `worker8` | same as username |

Kiosks: open `http://localhost:5173/kiosk?key=dev-kiosk-pack` (also `dev-kiosk-recv`, `dev-kiosk-front`). The page keeps the key and sends it with every badge tap (NFR-4.5).

### Running the API without Docker

```bash
cd apps/api
export DATABASE_URL=postgres://shiftdeck:shiftdeck@localhost:5432/shiftdeck
cargo run                 # API on :3000
cargo test                # needs DATABASE_URL; each DB test gets a fresh database
cargo fmt && cargo clippy --all-targets -- -D warnings
```

### Configuration

| Variable | Default | Purpose |
|---|---|---|
| `DATABASE_URL` | (required) | PostgreSQL connection string |
| `APP_ENV` | `development` | `production` sets the `Secure` cookie flag and disables the simulator and seed (C3) |
| `BIND_ADDR` | `0.0.0.0:3000` | API listen address |
| `ORG_TZ` | `America/Detroit` | Time zone of shift, slot and availability times |
| `SMTP_HOST`, `SMTP_PORT` | unset, `1025` | SMTP server; when `SMTP_HOST` is unset, emails are only logged |
| `MAIL_FROM` | `ShiftDeck <no-reply@shiftdeck.local>` | Sender address |
| `SIM_ENABLED` | `false` | Turns on `POST /api/sim/tick` outside production (C3) |

### Production notes

All browser traffic must use TLS (NFR-4.2). Put the API and the built web client behind a reverse proxy that terminates TLS, for example Caddy:

```
shiftdeck.example.edu {
    handle /api/* {
        reverse_proxy 127.0.0.1:3000
    }
    handle {
        root * /srv/shiftdeck/web
        try_files {path} /index.html
        file_server
    }
}
```

Set `APP_ENV=production`, point `SMTP_HOST` at the real mail provider, and keep PostgreSQL on a private network (NFR-4.4).

## 9. Testing

Backend tests run with `cargo test`; frontend tests with the test runner chosen for the web client. CI runs lint and all tests on every push to `main` and on pull requests (NFR-5.2). Step 3 test cases (equivalence classes, boundary values, basis paths) and their results live in `docs/testing/` and are traced in [`docs/TRACEABILITY.md`](./docs/TRACEABILITY.md).

## 10. Team

CIS 375, Fall 2026 — University of Michigan–Dearborn.

| Member | GitHub | Step 3 implementation part |
|---|---|---|
| Daniel Skliarov | [@Kcrill](https://github.com/Kcrill) | P1 Clock & Roster (kiosk, badge tap, live roster, timesheets) |
| Jimmie Turner | | P2 Scheduling (demand templates, generator, Schedule Builder, publish) |
| Yaseen | | P3 Worker self-service & swaps (Worker Home, My Schedule, Open Shifts, Availability, swaps) |
| Alpaslan Arslan | [@alpaslan-exe](https://github.com/alpaslan-exe) | P4 Accounts, platform & time off (auth, User Admin, time off, Docker, CI) |

## 11. License

MIT. See [`LICENSE`](./LICENSE).
