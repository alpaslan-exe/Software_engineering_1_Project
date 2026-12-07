# Black-box tests: `ClockController.handleBadgeTap()`

Author: Daniel Skliarov (P1 Clock & Roster)
Step 3 brief §3.2.1: equivalence-class and boundary-value test design for one important control class.
Implementation: `apps/api/src/control/clock_controller.rs` · Automated tests: `apps/api/tests/p1_clock_blackbox.rs`

## 1. Unit under test

`POST /api/kiosk/badge-tap` with header `X-Kiosk-Key` and body `{badgeId, stationId}` calls
`ClockController::handle_badge_tap(kiosk, badge_id, station_id, now)`. The tests treat it as a black box:
they set up the database, send one tap at a chosen time `now`, and check the result and the rows it leaves
behind. The two kiosk-key cases (BB-02, BB-03) go through the HTTP endpoint, because the key is checked at
the boundary before the controller runs; every other case calls the controller with a fixed `now`, so a tap
can land exactly on a boundary. Requirements covered: FR-2.1–2.1.6, FR-2.2–2.2.2, FR-2.4, FR-2.5, NFR-4.5.

FR-2.1.7 (repeat tap within 60 s) and FR-2.1.8 (a new badge interrupts a message) are kiosk-page rules
(`ClockKioskUI.isRepeatTap`) and are tested in the web tests, not here.

## 2. Test fixture

- Station **PACK** with kiosk **K1** (key `test-kiosk-pack`); station **RECV** with no kiosk under test.
- Worker **Ana**, badge `B1001`, active, weekly cap 40 h. Worker **Bo**, badge `B1002`, **inactive**.
- A **published** scheduled shift for Ana at PACK on Mon 2026-12-07, **09:00–17:00** (America/Detroit).
  Times below are local; `S` = 09:00 (start), `E` = 17:00 (end).

## 3. Equivalence classes

| Input | Valid classes | Invalid classes |
|---|---|---|
| I1 Kiosk key (`X-Kiosk-Key`) | **V1** key of an active kiosk | **X1** header missing · **X2** unknown key |
| I2 `stationId` | **V2** equals the kiosk's station | **X3** another station |
| I3 `badgeId` | **V3** badge of an active worker | **X4** unknown badge · **X5** badge of an inactive worker |
| I4 Worker's open shift | **V4** none · **V5** open, opened ≤ 16 h ago · **V6** open, opened > 16 h ago | — |
| I5 Clock-in time vs. a scheduled shift at this station | **V7** no scheduled shift (walk-in) · **V8** in `[S − 15 min, S + 5 min]` (linked, on time) · **V9** in `(S + 5 min, E]` (linked, late) · **V10** outside `[S − 15 min, E]` (walk-in) | — |
| I6 Clock-out time vs. the linked shift's end | **V11** at or after `E − 5 min` (not early) · **V12** before `E − 5 min` (early) | — |

## 4. Boundary values

| Boundary | Values tested | Why |
|---|---|---|
| Start of the clock-in window `S − 15 min` (FR-2.1.4) | `S − 16 min`, `S − 15 min` | last walk-in minute / first linked minute |
| Late threshold `S + 5 min` (FR-2.4) | `S + 5 min`, `S + 6 min` | not late / late |
| End of the clock-in window `E` (FR-2.1.4) | `E`, `E + 1 min` | still linked / walk-in again |
| Auto-close age `16 h` (FR-2.5) | `16 h 00 min 00 s`, `16 h 00 min 01 s` | clock out / auto-close then clock in |
| Early threshold `E − 5 min` (FR-2.4) | `E − 6 min`, `E − 5 min` | early / not early |

## 5. Test cases

One test per invalid class (so a failure points at one cause); valid classes are combined where they do not
interact (brief §3.2.3: minimum set). Each row lists the classes and boundaries it covers.

| ID | Covers | Input (`now`, setup) | Expected output | Actual |
|---|---|---|---|---|
| BB-01 | V1 V2 V3 V4 V7 | Ana taps at PACK, 10:00 Tue 2026-12-08 (no scheduled shift that day), no open shift | 200 `clock_in`, `firstName` "Ana", `minutesLate` null; new open shift at PACK, `is_walk_in` true, not linked | 200 `clock_in`, "Ana", `minutesLate` null; open walk-in shift at PACK. **Pass** |
| BB-02 | X1 | no `X-Kiosk-Key` header | 401 `INVALID_KIOSK_KEY`; no shift written | 401 `INVALID_KIOSK_KEY`; 0 shifts. **Pass** |
| BB-03 | X2 | `X-Kiosk-Key: wrong-key` | 401 `INVALID_KIOSK_KEY`; no shift written | 401 `INVALID_KIOSK_KEY`; 0 shifts. **Pass** |
| BB-04 | X3 | valid K1 key, `stationId` = RECV | 403 `KIOSK_STATION_MISMATCH`; no shift written | 403 `KIOSK_STATION_MISMATCH`; 0 shifts. **Pass** |
| BB-05 | X4 | `badgeId` "B9999" | 404 `UNKNOWN_BADGE`, message "Unknown badge"; no shift written | 404 `UNKNOWN_BADGE`, "Unknown badge"; 0 shifts. **Pass** |
| BB-06 | X5 | Bo's badge `B1002` (inactive) | 404 `UNKNOWN_BADGE`; no shift written | 404 `UNKNOWN_BADGE`; 0 shifts. **Pass** |
| BB-07 | V10, boundary `S − 16` | Ana taps at 08:44 | 200 `clock_in`, walk-in, not linked | 200 `clock_in`, walk-in, not linked. **Pass** |
| BB-08 | V8, boundary `S − 15` | Ana taps at 08:45 | 200 `clock_in`, linked to the 09:00 shift, `is_late` false, `minutesLate` null | 200 `clock_in`, linked, not late, `minutesLate` null. **Pass** |
| BB-09 | V8, boundary `S + 5` | Ana taps at 09:05 | 200 `clock_in`, linked, `is_late` false, `minutesLate` 5 | 200 `clock_in`, linked, not late, `minutesLate` 5. **Pass** |
| BB-10 | V9, boundary `S + 6` | Ana taps at 09:06 | 200 `clock_in`, linked, `is_late` true, `minutesLate` 6 | 200 `clock_in`, linked, late, `minutesLate` 6. **Pass** |
| BB-11 | V9, boundary `E` | Ana taps at 17:00 | 200 `clock_in`, linked, `is_late` true, `minutesLate` 480 | 200 `clock_in`, linked, late, `minutesLate` 480. **Pass** |
| BB-12 | V10, boundary `E + 1` | Ana taps at 17:01 | 200 `clock_in`, walk-in, not linked | 200 `clock_in`, walk-in, not linked. **Pass** |
| BB-13 | V5, boundary `16 h` | Ana has an open shift from 18:00 Sun; taps at 10:00:00 Mon (exactly 16 h) | 200 `clock_out`, `durationMinutes` 960; shift closed with `close_kind` "tap" | 200 `clock_out`, `durationMinutes` 960, `close_kind` "tap". **Pass** |
| BB-14 | V6, boundary `16 h + 1 s` | open shift from 18:00 Sun; taps at 10:00:01 Mon | 200 `clock_in`; old shift closed at 02:00 Mon (clock-in + 8 h) with `is_auto_closed` true and `close_kind` "auto"; the new shift is linked to the 09:00 shift, `is_late` true, `minutesLate` 60 | 200 `clock_in`; old shift closed at 02:00, auto-closed; new shift linked, late, `minutesLate` 60. **Pass** |
| BB-15 | V5 V12, boundary `E − 6` | Ana clocked in (linked) at 09:00; taps at 16:54 | 200 `clock_out`, `durationMinutes` 474, `is_early` true; scheduled shift `completed` | 200 `clock_out`, `durationMinutes` 474, early; scheduled shift `completed`. **Pass** |
| BB-16 | V5 V11, boundary `E − 5` | Ana clocked in (linked) at 09:00; taps at 16:55 | 200 `clock_out`, `durationMinutes` 475, `is_early` false; scheduled shift `completed` | 200 `clock_out`, `durationMinutes` 475, not early; scheduled shift `completed`. **Pass** |
| BB-17 | V9 + missed shift (ARCHITECTURE §7 P1 rule) | Ana's shift already marked `missed`; taps at 09:20 | 200 `clock_in`, linked, `is_late` true, `minutesLate` 20; scheduled shift back to `scheduled` | 200 `clock_in`, linked, late, `minutesLate` 20; scheduled shift back to `scheduled`. **Pass** |

Every class (V1–V12, X1–X5) and every boundary value in §4 is covered by at least one test.

## 6. Results

Command: `cargo test --locked --test p1_clock_blackbox` (from `apps/api`, with `DATABASE_URL` set). Run on Dec 4, 2026.

| Result | Count |
|---|---|
| Passed | 17 of 17 designed cases (plus 1 wiring check through the endpoint with a valid key) |
| Failed | 0 |

```
running 18 tests
test bb_01_walk_in_clock_in_with_no_scheduled_shift ... ok
test bb_02_missing_kiosk_key_is_rejected ... ok
test bb_03_unknown_kiosk_key_is_rejected ... ok
test bb_04_station_of_another_kiosk_is_rejected ... ok
test bb_05_unknown_badge_is_rejected ... ok
test bb_06_inactive_worker_badge_is_rejected ... ok
test bb_07_sixteen_minutes_before_start_is_a_walk_in ... ok
test bb_08_fifteen_minutes_before_start_links_on_time ... ok
test bb_09_five_minutes_after_start_is_not_late ... ok
test bb_10_six_minutes_after_start_is_late ... ok
test bb_11_clock_in_at_the_scheduled_end_still_links ... ok
test bb_12_one_minute_after_the_end_is_a_walk_in ... ok
test bb_13_open_exactly_16_hours_clocks_out ... ok
test bb_14_open_16_hours_and_1_second_auto_closes_then_clocks_in ... ok
test bb_15_clock_out_six_minutes_before_end_is_early ... ok
test bb_16_clock_out_five_minutes_before_end_is_not_early ... ok
test bb_17_missed_shift_links_when_the_worker_arrives_late ... ok
test endpoint_with_valid_key_clocks_in ... ok

test result: ok. 18 passed; 0 failed
```

Each test function is named after its ID (`bb_01_…` to `bb_17_…`), so a failure in CI points straight at a row above.

**CI run:** the same tests run automatically on every push and pull request. Green run on `main` at commit `ce97d34` (Dec 6, 2026), the last code change before submission, with all 18 tests in `p1_clock_blackbox` passing: [GitHub Actions run 47716177699](https://github.com/alpaslan-exe/Software_engineering_1_Project/actions/runs/47716177699).
