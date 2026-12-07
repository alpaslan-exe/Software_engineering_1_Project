# Basis-path tests: `ClockController.handleBadgeTap()`

Author: Daniel Skliarov (P1 Clock & Roster)
Step 3 brief §3.2.2: basis-path (white-box) testing of a method with complex application logic.
Implementation: `apps/api/src/control/clock_controller.rs` (`handle_badge_tap`) · Automated tests: `apps/api/tests/p1_clock_basis_path.rs`

## 1. The method

`handle_badge_tap(kiosk, badge_id, station_id, now)` decides what one badge tap at a kiosk does.
The details (linking to a scheduled shift, late and early flags) live in the private helpers
`clock_in`, `clock_out` and `auto_close`, which the black-box tests cover; the method itself keeps
only the top-level decisions, so its flow graph stays small and every path is meaningful:

```rust
if station_id != kiosk.station_id { return Err(KIOSK_STATION_MISMATCH) }        // D1
let Some(worker) = find_active_by_badge(badge_id) else { return Err(UNKNOWN_BADGE) } // D2
match find_open_shift(worker) {                                                     // D3
    None => clock_in(..),
    Some(open) if now - open.clock_in <= 16 h => clock_out(..),                     // D4
    Some(open) => { auto_close(open); clock_in(..) }
}
commit; return result
```

## 2. Flow graph

```mermaid
flowchart TD
    N1([1 start]) --> D1{D1: station of this kiosk?}
    D1 -- no --> N2[2 return 403 KIOSK_STATION_MISMATCH]
    D1 -- yes --> D2{D2: active worker with this badge?}
    D2 -- no --> N3[3 return 404 UNKNOWN_BADGE]
    D2 -- yes --> D3{D3: worker has an open shift?}
    D3 -- no --> N4[4 clock_in]
    D3 -- yes --> D4{D4: open shift ≤ 16 h old?}
    D4 -- yes --> N5[5 clock_out]
    D4 -- no --> N6[6 auto_close, then clock_in]
    N4 --> N7([7 commit, return result])
    N5 --> N7
    N6 --> N7
    N2 --> N8([exit])
    N3 --> N8
    N7 --> N8
```

## 3. Cyclomatic complexity

- **Decisions:** D1, D2, D3, D4 (four binary decisions) → V(G) = 4 + 1 = **5**
- **Regions** of the planar graph: 4 enclosed + 1 outside = **5**
- **Edges − nodes + 2:** the graph above has 15 edges and 12 nodes → 15 − 12 + 2 = **5**

So a basis set has **5 independent paths**, and 5 test cases are enough to execute every
statement and every branch of the method.

## 4. Basis paths and test cases

| ID | Path | Input | Expected output | Actual |
|---|---|---|---|---|
| BP-C-01 | 1 → D1(no) → 2 | Valid kiosk at PACK, `stationId` = RECV | 403 `KIOSK_STATION_MISMATCH` | 403 `KIOSK_STATION_MISMATCH`. **Pass** |
| BP-C-02 | 1 → D1(yes) → D2(no) → 3 | Badge "NOPE" | 404 `UNKNOWN_BADGE` | 404 `UNKNOWN_BADGE`. **Pass** |
| BP-C-03 | 1 → D1 → D2(yes) → D3(no) → 4 → 7 | Ana, no open shift, Mon 09:00 | `clock_in`; 1 shift; nothing auto-closed | `clock_in`; 1 shift; `auto_closed` none. **Pass** |
| BP-C-04 | 1 → D1 → D2 → D3(yes) → D4(yes) → 5 → 7 | Ana open since 09:00 (linked); tap at 17:00 | `clock_out` of that shift, `durationMinutes` 480 | `clock_out`, same shift, 480. **Pass** |
| BP-C-05 | 1 → D1 → D2 → D3(yes) → D4(no) → 6 → 7 | Ana open since Sat 09:00; tap Mon 09:00 | old shift closed at Sat 17:00 with `is_auto_closed`; new `clock_in`; 2 shifts | as expected. **Pass** |

## 5. Results

Command: `cargo test --locked --test p1_clock_basis_path` (from `apps/api`, with `DATABASE_URL` set). Run on Dec 4, 2026.

```
running 5 tests
test bp_c_01_station_mismatch ... ok
test bp_c_02_unknown_badge ... ok
test bp_c_03_no_open_shift_clocks_in ... ok
test bp_c_04_recent_open_shift_clocks_out ... ok
test bp_c_05_stale_open_shift_is_auto_closed_then_clocks_in ... ok

test result: ok. 5 passed; 0 failed
```

All 5 independent paths pass, so every statement and branch of `handle_badge_tap` has been executed.

**CI run:** the same tests run automatically on every push and pull request. Green run on `main` at commit `ce97d34` (Dec 6, 2026), the last code change before submission, with all 5 tests in `p1_clock_basis_path` passing: [GitHub Actions run 47716177699](https://github.com/alpaslan-exe/Software_engineering_1_Project/actions/runs/47716177699).
