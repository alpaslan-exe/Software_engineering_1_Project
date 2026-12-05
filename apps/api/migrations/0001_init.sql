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
