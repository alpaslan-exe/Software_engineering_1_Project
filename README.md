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

| Layer | Tech |
|---|---|
| Backend | **Rust** (web framework chosen in the architecture phase) |
| Frontend | **JavaScript** single-page app (framework chosen in the architecture phase) |
| Realtime | WebSocket push from the API to open roster / queue screens (NFR-2.2) |
| Database | **PostgreSQL 16** with versioned SQL migrations |
| Auth | Session cookies, salted one-way password hashes (NFR-4.1), role-based (manager / supervisor / worker), 30-minute idle timeout (NFR-4.3) |
| Email | SMTP; a local test mail server in Docker Compose for development (IR-3.1) |
| Simulator | Dev-only tool that generates demo clock-in/out events (C3: disabled in production) |
| Dev / CI | Docker Compose (NFR-5.1), GitHub Actions running lint + tests on every push (NFR-5.2) |

Constraint C2 (REQUIREMENTS §1.4): Rust for the server, PostgreSQL 16 for storage. Library choices (web framework, database crate, frontend framework, test tools) are recorded here once the team decides them.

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

Requirements specification in [`docs/REQUIREMENTS.md`](./docs/REQUIREMENTS.md). Full feature matrix in [`docs/FEATURES.md`](./docs/FEATURES.md). UI mockups in [`docs/MOCKUPS.md`](./docs/MOCKUPS.md). Requirement → design → code → test tracking in [`docs/TRACEABILITY.md`](./docs/TRACEABILITY.md).

> **Source of truth.** The Step 1–2 report is the master copy of the requirements and design. Everything in `docs/` mirrors it. If you change a requirement or diagram, change the report and the repo together in the same pull request.

## 4. UML

All diagrams, with sources and re-render instructions: [`docs/uml/`](./docs/uml).

- Use case diagram + descriptions (UC-01 … UC-23) — [`docs/uml/use-cases.md`](./docs/uml/use-cases.md)
- Sequence diagrams — [clock in](./docs/uml/img/sequence-clock-in.svg), [clock out](./docs/uml/img/sequence-clock-out.svg)
- Class diagram — [`docs/uml/img/class-diagram.svg`](./docs/uml/img/class-diagram.svg)
- Dialog maps — [kiosk](./docs/uml/img/dialog-map-kiosk.svg), [web application](./docs/uml/img/dialog-map-web.svg)

## 5. Repository Layout

```
.
├── apps/
│   ├── api/            # Rust API server (internal layout set in the architecture phase)
│   │   ├── src/
│   │   │   ├── routes/         # boundary: HTTP endpoints
│   │   │   ├── realtime/       # boundary: WebSocket push
│   │   │   ├── domain/         # control: ClockController, SwapController, …
│   │   │   ├── db/             # entity: repositories for each table
│   │   │   └── auth/           # sessions, role checks
│   │   └── migrations/
│   ├── web/            # JavaScript SPA (worker + supervisor + manager views)
│   │   └── src/
│   │       ├── pages/          # one page per screen in REQUIREMENTS §4.1:
│   │       │                   #   ClockKiosk, LogIn, WorkerHome, MySchedule,
│   │       │                   #   OpenShifts, SwapInbox, TimeOff, Availability,
│   │       │                   #   SupervisorQueue, ScheduleBuilder, LiveRoster,
│   │       │                   #   Timesheets, UserAdmin
│   │       ├── components/
│   │       ├── hooks/
│   │       └── api/            # client wrappers for the REST API
│   └── simulator/      # synthetic clock events for the demo
├── docs/
│   ├── REQUIREMENTS.md
│   ├── FEATURES.md
│   ├── MOCKUPS.md       # + mockups/ (screen images)
│   ├── TRACEABILITY.md
│   └── uml/             # src/ (diagram sources) + img/ (SVG, PNG)
├── docker-compose.yml   # (added in the project setup PR)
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

Backend tests run with `cargo test`; frontend tests with the test runner chosen for the web client. CI runs lint and all tests on every push to `main` and on pull requests (NFR-5.2). Step 3 test cases (equivalence classes, boundary values, basis paths) are tracked in [`docs/TRACEABILITY.md`](./docs/TRACEABILITY.md).

## 10. Team

CIS 375, Fall 2026 — University of Michigan–Dearborn.

## 11. License

MIT. See [`LICENSE`](./LICENSE).
