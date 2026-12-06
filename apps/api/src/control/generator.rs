//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! `generator::generate` «control»: the schedule generator of UC-17 (FR-5.3.2).
//! It is a **pure function**: no database, no clock, no randomness. The
//! controller loads everything it needs into an [`Input`] (times already turned
//! into UTC instants) and stores the [`Output`]. That keeps it fast to unit-test
//! and easy to basis-path-test (`docs/testing/basis-path-generator.md`).
//!
//! Rules (ARCHITECTURE §7 P2):
//! 1. Any active worker without availability or an hour cap → [`MissingInputs`] (FR-5.3.1).
//! 2. Demand slots expand into head-count units, sorted by start time, then
//!    station code, then slot ID.
//! 3. A worker can take a unit when an `available`/`preferred` window contains
//!    it, no `unavailable` window or approved time off overlaps it, it overlaps
//!    none of their shifts, and their minutes + the unit stay within their cap.
//! 4. Among those, pick a `preferred` window first, then the fewest scheduled
//!    minutes, then the lowest worker ID. No candidate → an open (unfilled) unit.

use chrono::{DateTime, Utc};
use serde::Serialize;

/// A time window `[starts_at, ends_at)` in UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

impl Span {
    pub fn new(starts_at: DateTime<Utc>, ends_at: DateTime<Utc>) -> Self {
        Self { starts_at, ends_at }
    }

    pub fn minutes(&self) -> i64 {
        (self.ends_at - self.starts_at).num_minutes()
    }

    /// True when the two spans share any time (touching ends do not overlap).
    pub fn overlaps(&self, other: &Span) -> bool {
        self.starts_at < other.ends_at && other.starts_at < self.ends_at
    }

    /// True when `other` lies completely inside this span.
    pub fn contains(&self, other: &Span) -> bool {
        self.starts_at <= other.starts_at && other.ends_at <= self.ends_at
    }
}

/// How a worker marked an availability window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preference {
    Preferred,
    Available,
    Unavailable,
}

/// One availability window of the week, already placed on its date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub span: Span,
    pub preference: Preference,
}

/// One active worker as the generator sees them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerInput {
    pub id: i64,
    pub name: String,
    /// `workers.weekly_hour_cap`; `None` = not set (FR-5.3.1).
    pub hour_cap: Option<i32>,
    /// Whether the worker has any availability rows at all (FR-5.3.1).
    pub has_availability: bool,
    /// The worker's windows placed on the dates of the week.
    pub windows: Vec<Window>,
    /// Approved time off, as whole local days (FR-3.4).
    pub time_off: Vec<Span>,
    /// Shifts they already hold that week outside this run (counted for overlap and cap).
    pub busy: Vec<Span>,
}

/// One demand slot of the template, placed on its date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotInput {
    pub slot_id: i64,
    pub station_id: i64,
    pub station_code: String,
    pub span: Span,
    pub head_count: i32,
}

/// Everything the generator needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub slots: Vec<SlotInput>,
    pub workers: Vec<WorkerInput>,
}

/// One head-count unit of the result; `worker_id` `None` = unfilled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Assignment {
    pub slot_id: i64,
    pub station_id: i64,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub worker_id: Option<i64>,
}

/// The generated draft.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub assignments: Vec<Assignment>,
}

impl Output {
    /// Number of head-count units nobody could take.
    pub fn unfilled_count(&self) -> usize {
        self.assignments
            .iter()
            .filter(|a| a.worker_id.is_none())
            .count()
    }

    /// Filled slot hours ÷ demanded slot hours, as a percentage (100 when nothing is demanded).
    pub fn coverage_pct(&self) -> f64 {
        coverage_pct(
            self.assignments
                .iter()
                .map(|a| (Span::new(a.starts_at, a.ends_at), a.worker_id.is_some())),
        )
    }
}

/// Coverage of `(span, filled)` units, in percent, rounded to one decimal.
pub fn coverage_pct(units: impl Iterator<Item = (Span, bool)>) -> f64 {
    let (mut filled, mut demanded) = (0i64, 0i64);
    for (span, is_filled) in units {
        demanded += span.minutes();
        if is_filled {
            filled += span.minutes();
        }
    }
    if demanded == 0 {
        return 100.0;
    }
    (filled as f64 * 1000.0 / demanded as f64).round() / 10.0
}

/// One worker that blocks generation, and what is missing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub worker_id: i64,
    pub name: String,
    /// `"availability"` and/or `"hourCap"`.
    pub missing: Vec<&'static str>,
}

/// FR-5.3.1: the generator refuses to run while any active worker lacks inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingInputs {
    pub missing: Vec<Missing>,
}

/// FR-5.3.2: builds a draft schedule from the demand slots and the workers.
///
/// Decisions (the basis-path design counts these five, so V(G) = 6):
/// D1 inputs missing → error; D2 another unit to place; D3 another worker to
/// try; D4 this worker can take the unit; D5 a candidate was found.
pub fn generate(input: &Input) -> Result<Output, MissingInputs> {
    let missing = missing_inputs(&input.workers);
    if !missing.is_empty() {
        // D1
        return Err(MissingInputs { missing });
    }
    let mut workers: Vec<WorkerState> = input.workers.iter().map(WorkerState::new).collect();
    let mut assignments = Vec::new();
    for unit in expand_units(&input.slots) {
        // D2
        let mut best: Option<usize> = None;
        for (i, worker) in workers.iter().enumerate() {
            // D3
            if worker.can_take(&unit) {
                // D4
                best = better_of(best, i, &workers, &unit);
            }
        }
        let worker_id = if let Some(i) = best {
            // D5
            workers[i].assign(&unit);
            Some(workers[i].id)
        } else {
            None
        };
        assignments.push(Assignment {
            slot_id: unit.slot_id,
            station_id: unit.station_id,
            starts_at: unit.span.starts_at,
            ends_at: unit.span.ends_at,
            worker_id,
        });
    }
    Ok(Output { assignments })
}

/// FR-5.3.1: active workers with no availability rows or no hour cap.
pub fn missing_inputs(workers: &[WorkerInput]) -> Vec<Missing> {
    workers
        .iter()
        .filter_map(|w| {
            let mut missing = Vec::new();
            if !w.has_availability {
                missing.push("availability");
            }
            if w.hour_cap.is_none() {
                missing.push("hourCap");
            }
            (!missing.is_empty()).then(|| Missing {
                worker_id: w.id,
                name: w.name.clone(),
                missing,
            })
        })
        .collect()
}

/// One head-count unit to fill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub slot_id: i64,
    pub station_id: i64,
    pub station_code: String,
    pub span: Span,
}

/// Each slot repeated `head_count` times, sorted by start, station code, slot ID.
pub fn expand_units(slots: &[SlotInput]) -> Vec<Unit> {
    let mut units: Vec<Unit> = slots
        .iter()
        .flat_map(|s| {
            (0..s.head_count.max(0)).map(move |_| Unit {
                slot_id: s.slot_id,
                station_id: s.station_id,
                station_code: s.station_code.clone(),
                span: s.span,
            })
        })
        .collect();
    units.sort_by(|a, b| {
        (a.span.starts_at, &a.station_code, a.slot_id).cmp(&(
            b.span.starts_at,
            &b.station_code,
            b.slot_id,
        ))
    });
    units
}

/// A worker during generation: inputs plus what has been assigned so far.
#[derive(Clone, Debug)]
struct WorkerState {
    id: i64,
    cap_minutes: i64,
    windows: Vec<Window>,
    blocked: Vec<Span>,
    taken: Vec<Span>,
    minutes: i64,
}

impl WorkerState {
    fn new(w: &WorkerInput) -> Self {
        Self {
            id: w.id,
            cap_minutes: i64::from(w.hour_cap.unwrap_or(0)) * 60,
            windows: w.windows.clone(),
            blocked: w.time_off.clone(),
            minutes: w.busy.iter().map(Span::minutes).sum(),
            taken: w.busy.clone(),
        }
    }

    /// Rule 3: available, not off, no overlap, within the cap.
    fn can_take(&self, unit: &Unit) -> bool {
        self.window_for(unit).is_some()
            && !self.blocked.iter().any(|b| b.overlaps(&unit.span))
            && !self.taken.iter().any(|t| t.overlaps(&unit.span))
            && self.minutes + unit.span.minutes() <= self.cap_minutes
    }

    /// The best window containing the unit, unless an `unavailable` window overlaps it.
    fn window_for(&self, unit: &Unit) -> Option<Preference> {
        if self
            .windows
            .iter()
            .any(|w| w.preference == Preference::Unavailable && w.span.overlaps(&unit.span))
        {
            return None;
        }
        let containing = self
            .windows
            .iter()
            .filter(|w| w.preference != Preference::Unavailable && w.span.contains(&unit.span));
        let mut best = None;
        for w in containing {
            if w.preference == Preference::Preferred {
                return Some(Preference::Preferred);
            }
            best = Some(Preference::Available);
        }
        best
    }

    /// Rule 4 as a sort key: preferred first, then fewest minutes, then lowest ID.
    fn rank(&self, unit: &Unit) -> (u8, i64, i64) {
        let preferred = self.window_for(unit) == Some(Preference::Preferred);
        (u8::from(!preferred), self.minutes, self.id)
    }

    fn assign(&mut self, unit: &Unit) {
        self.taken.push(unit.span);
        self.minutes += unit.span.minutes();
    }
}

/// Keeps the better of the current best candidate and worker `i` (rule 4).
fn better_of(best: Option<usize>, i: usize, workers: &[WorkerState], unit: &Unit) -> Option<usize> {
    match best {
        Some(b) if workers[b].rank(unit) <= workers[i].rank(unit) => Some(b),
        _ => Some(i),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    /// 2026-12-07 (a Monday) at `h:00` UTC.
    fn at(h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 7, h, 0, 0).unwrap()
    }

    fn span(a: u32, b: u32) -> Span {
        Span::new(at(a), at(b))
    }

    fn slot(id: i64, code: &str, a: u32, b: u32, head_count: i32) -> SlotInput {
        SlotInput {
            slot_id: id,
            station_id: id * 10,
            station_code: code.into(),
            span: span(a, b),
            head_count,
        }
    }

    fn worker(id: i64, pref: Preference, a: u32, b: u32) -> WorkerInput {
        WorkerInput {
            id,
            name: format!("W{id}"),
            hour_cap: Some(40),
            has_availability: true,
            windows: vec![Window {
                span: span(a, b),
                preference: pref,
            }],
            time_off: vec![],
            busy: vec![],
        }
    }

    fn workers_of(out: &Output) -> Vec<Option<i64>> {
        out.assignments.iter().map(|a| a.worker_id).collect()
    }

    // ---- Basis paths (docs/testing/basis-path-generator.md) ----

    /// BP-G-01: D1 true. A worker with no availability and no cap → MISSING_INPUTS.
    #[test]
    fn bp_g_01_missing_inputs_stop_generation() {
        let mut w = worker(1, Preference::Available, 8, 20);
        w.has_availability = false;
        w.hour_cap = None;
        let input = Input {
            slots: vec![slot(1, "PACK", 9, 13, 1)],
            workers: vec![w, worker(2, Preference::Available, 8, 20)],
        };
        let err = generate(&input).unwrap_err();
        assert_eq!(
            err.missing,
            vec![Missing {
                worker_id: 1,
                name: "W1".into(),
                missing: vec!["availability", "hourCap"]
            }]
        );
    }

    /// BP-G-02: D1 false, D2 false. No demand → an empty draft, 100 % coverage.
    #[test]
    fn bp_g_02_no_slots_gives_an_empty_draft() {
        let input = Input {
            slots: vec![],
            workers: vec![worker(1, Preference::Available, 8, 20)],
        };
        let out = generate(&input).unwrap();
        assert!(out.assignments.is_empty());
        assert_eq!(out.coverage_pct(), 100.0);
    }

    /// BP-G-03: D2 true, D3 false. No workers → the unit stays open.
    #[test]
    fn bp_g_03_no_workers_leaves_the_unit_open() {
        let input = Input {
            slots: vec![slot(1, "PACK", 9, 13, 1)],
            workers: vec![],
        };
        let out = generate(&input).unwrap();
        assert_eq!(workers_of(&out), vec![None]);
        assert_eq!(out.unfilled_count(), 1);
    }

    /// BP-G-04: D3 true, D4 false, D5 false. The only worker is not available then → open.
    #[test]
    fn bp_g_04_unavailable_worker_leaves_the_unit_open() {
        let input = Input {
            slots: vec![slot(1, "PACK", 9, 13, 1)],
            workers: vec![worker(1, Preference::Available, 14, 20)],
        };
        let out = generate(&input).unwrap();
        assert_eq!(workers_of(&out), vec![None]);
        assert_eq!(out.coverage_pct(), 0.0);
    }

    /// BP-G-05: D4 true, D5 true. One eligible worker gets the unit.
    #[test]
    fn bp_g_05_eligible_worker_is_assigned() {
        let input = Input {
            slots: vec![slot(1, "PACK", 9, 13, 1)],
            workers: vec![worker(1, Preference::Available, 8, 20)],
        };
        let out = generate(&input).unwrap();
        assert_eq!(workers_of(&out), vec![Some(1)]);
        assert_eq!(out.coverage_pct(), 100.0);
    }

    /// BP-G-06: D4 true twice. Two eligible workers → the preferred one wins.
    #[test]
    fn bp_g_06_preferred_worker_wins_over_available() {
        let input = Input {
            slots: vec![slot(1, "PACK", 9, 13, 1)],
            workers: vec![
                worker(1, Preference::Available, 8, 20),
                worker(2, Preference::Preferred, 8, 20),
            ],
        };
        let out = generate(&input).unwrap();
        assert_eq!(workers_of(&out), vec![Some(2)]);
    }

    // ---- Other rules ----

    #[test]
    fn fewest_minutes_then_lowest_id_break_ties() {
        let input = Input {
            slots: vec![slot(1, "PACK", 9, 11, 1), slot(2, "PACK", 12, 14, 2)],
            workers: vec![
                worker(2, Preference::Available, 8, 20),
                worker(1, Preference::Available, 8, 20),
            ],
        };
        let out = generate(&input).unwrap();
        // 09:00 → W1 (lowest ID); 12:00 → W2 (fewer minutes), then W1.
        assert_eq!(workers_of(&out), vec![Some(1), Some(2), Some(1)]);
    }

    #[test]
    fn hour_cap_time_off_unavailable_and_overlap_are_respected() {
        let mut capped = worker(1, Preference::Available, 8, 20);
        capped.hour_cap = Some(3);
        let mut off = worker(2, Preference::Available, 8, 20);
        off.time_off = vec![span(0, 23)];
        let mut blocked = worker(3, Preference::Available, 8, 20);
        blocked.windows.push(Window {
            span: span(10, 11),
            preference: Preference::Unavailable,
        });
        let mut busy = worker(4, Preference::Available, 8, 20);
        busy.busy = vec![span(12, 13)];
        let input = Input {
            slots: vec![slot(1, "PACK", 9, 13, 1)],
            workers: vec![capped, off, blocked, busy],
        };
        let out = generate(&input).unwrap();
        assert_eq!(workers_of(&out), vec![None]);
    }

    #[test]
    fn a_worker_never_gets_two_overlapping_units() {
        let input = Input {
            slots: vec![slot(1, "PACK", 9, 13, 2)],
            workers: vec![worker(1, Preference::Available, 8, 20)],
        };
        let out = generate(&input).unwrap();
        assert_eq!(workers_of(&out), vec![Some(1), None]);
        assert_eq!(out.coverage_pct(), 50.0);
    }

    #[test]
    fn units_are_sorted_by_start_then_station_code() {
        let units = expand_units(&[
            slot(3, "RECV", 9, 13, 1),
            slot(1, "PACK", 14, 18, 1),
            slot(2, "FRONT", 9, 13, 2),
        ]);
        let order: Vec<(i64, &str)> = units
            .iter()
            .map(|u| (u.slot_id, u.station_code.as_str()))
            .collect();
        assert_eq!(
            order,
            vec![(2, "FRONT"), (2, "FRONT"), (3, "RECV"), (1, "PACK")]
        );
    }

    #[test]
    fn coverage_is_filled_over_demanded_hours() {
        let units = vec![(span(9, 13), true), (span(13, 15), false)];
        assert_eq!(coverage_pct(units.into_iter()), 66.7);
    }

    #[test]
    fn fifty_workers_one_week_is_fast() {
        // NFR-2.3: well under 10 s; this runs in milliseconds.
        let workers: Vec<WorkerInput> = (1..=50)
            .map(|id| worker(id, Preference::Available, 0, 23))
            .collect();
        let slots: Vec<SlotInput> = (0..21)
            .map(|i| slot(i, "PACK", (i % 3) as u32 * 7, (i % 3) as u32 * 7 + 6, 5))
            .collect();
        let start = std::time::Instant::now();
        let out = generate(&Input { slots, workers }).unwrap();
        assert_eq!(out.assignments.len(), 105);
        assert!(start.elapsed().as_secs() < 1);
    }
}
