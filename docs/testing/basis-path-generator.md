# Basis-path tests: `generator::generate`

Author: Daniel Skliarov (built for P2 Scheduling)
Step 3 brief §3.2.2: basis-path (white-box) testing of a second method with complex application logic.
Implementation: `apps/api/src/control/generator.rs` (`generate`) · Automated tests: unit tests `bp_g_01_…` to `bp_g_06_…` in the same file

## 1. The method

`generate(input)` builds a draft schedule (FR-5.3.2). It is a pure function: the controller passes the
demand slots and every active worker (availability windows, hour cap, approved time off, other shifts)
as UTC spans, and stores the result. The detailed rules live in small helpers that are unit-tested on
their own (`missing_inputs`, `expand_units`, `can_take`, `rank`, `better_of`); `generate` keeps only the
control flow, so its flow graph is small and every path means something:

```rust
let missing = missing_inputs(&input.workers);
if !missing.is_empty() { return Err(MissingInputs { missing }) }        // D1
for unit in expand_units(&input.slots) {                                 // D2
    let mut best = None;
    for (i, worker) in workers.iter().enumerate() {                      // D3
        if worker.can_take(&unit) {                                      // D4
            best = better_of(best, i, &workers, &unit);
        }
    }
    let worker_id = if let Some(i) = best { assign(i); Some(id) }        // D5
                    else { None };                                       // open (unfilled) unit
    assignments.push(...);
}
Ok(Output { assignments })
```

## 2. Flow graph

```mermaid
flowchart TD
    N1([1 start: compute missing]) --> D1{D1: inputs missing?}
    D1 -- yes --> N2[2 return Err MISSING_INPUTS]
    D1 -- no --> D2{D2: another unit?}
    D2 -- no --> N9([9 return Ok output])
    D2 -- yes --> N3[3 best = none]
    N3 --> D3{D3: another worker?}
    D3 -- yes --> D4{D4: worker can take unit?}
    D4 -- yes --> N4[4 best = better_of]
    D4 -- no --> D3
    N4 --> D3
    D3 -- no --> D5{D5: candidate found?}
    D5 -- yes --> N5[5 assign worker]
    D5 -- no --> N6[6 leave unit open]
    N5 --> N7[7 push assignment]
    N6 --> N7
    N7 --> D2
    N2 --> N10([10 exit])
    N9 --> N10
```

## 3. Cyclomatic complexity

- **Decisions:** D1, D2, D3, D4, D5 (five binary decisions) → V(G) = 5 + 1 = **6**
- **Regions** of the planar graph: 5 enclosed + 1 outside = **6**
- **Edges − nodes + 2:** the graph above has 18 edges and 14 nodes (N1–N7, N9, N10 and D1–D5)
  → 18 − 14 + 2 = **6**

So a basis set has **6 independent paths**, and 6 test cases are enough to execute every statement and
every branch of `generate`.

## 4. Basis paths and test cases

Fixture (in the tests): Monday 2026-12-07; slot PACK 09:00–13:00 (head count 1 unless stated); workers
with a 40 h cap and one availability window.

| ID | Path | Input | Expected output | Actual |
|---|---|---|---|---|
| BP-G-01 | 1 → D1(yes) → 2 | Worker 1 has no availability and no cap; worker 2 is complete | `Err`, missing = [worker 1: `availability`, `hourCap`] | as expected. **Pass** |
| BP-G-02 | 1 → D1(no) → D2(no) → 9 | No slots, one worker | `Ok`, no assignments, coverage 100 % | as expected. **Pass** |
| BP-G-03 | 1 → D1 → D2(yes) → 3 → D3(no) → D5(no) → 6 → 7 → D2(no) → 9 | One slot, no workers | one unit, `worker_id` none, unfilled 1 | as expected. **Pass** |
| BP-G-04 | … → D3(yes) → D4(no) → D3(no) → D5(no) → 6 → 7 → … | One slot 09:00–13:00; the worker is only available 14:00–20:00 | one open unit, coverage 0 % | as expected. **Pass** |
| BP-G-05 | … → D3(yes) → D4(yes) → 4 → D3(no) → D5(yes) → 5 → 7 → … | One slot; worker available 08:00–20:00 | unit assigned to worker 1, coverage 100 % | as expected. **Pass** |
| BP-G-06 | … → D3(yes) → D4(yes) → 4 → D3(yes) → D4(yes) → 4 → D3(no) → D5(yes) → … | One slot; worker 1 *available*, worker 2 *preferred* | unit assigned to worker 2 (preferred first) | as expected. **Pass** |

BP-G-06 adds the inner-loop back edge after a candidate was found (`4 → D3` taken twice), which no other
path combines with D5(yes); together the six paths cover every edge of the graph.

## 5. Results

Command: `cargo test --locked --lib bp_g` (from `apps/api`). Run on Dec 6, 2026.

```
running 6 tests
test control::generator::tests::bp_g_01_missing_inputs_stop_generation ... ok
test control::generator::tests::bp_g_02_no_slots_gives_an_empty_draft ... ok
test control::generator::tests::bp_g_03_no_workers_leaves_the_unit_open ... ok
test control::generator::tests::bp_g_04_unavailable_worker_leaves_the_unit_open ... ok
test control::generator::tests::bp_g_05_eligible_worker_is_assigned ... ok
test control::generator::tests::bp_g_06_preferred_worker_wins_over_available ... ok

test result: ok. 6 passed; 0 failed
```

All 6 independent paths pass. The rule helpers have their own unit tests in the same file (tie-breaks by
fewest minutes then lowest ID, hour cap, time off, `unavailable` windows, overlaps, unit order, coverage,
and 50 workers × one week finishing in well under a second for NFR-2.3).

**CI run:** the same tests run automatically on every push and pull request. Green run on `main` at commit `ce97d34` (Dec 6, 2026), the last code change before submission, with all 6 `bp_g` tests passing: [GitHub Actions run 47716177699](https://github.com/alpaslan-exe/Software_engineering_1_Project/actions/runs/47716177699).
