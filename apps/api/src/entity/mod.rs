//! «entity» classes: one file per entity, holding its struct and its SQL.
//! Entity files belong to their table's owner (ARCHITECTURE §2, §8).

// P4 Accounts, platform & time off
pub mod employee;
pub mod session;
pub mod time_off_request;
pub mod worker;
// P3 Worker self-service & swaps
pub mod availability;
pub mod swap_request;
// P1 Clock & Roster
pub mod kiosk;
pub mod live_roster;
pub mod shift;
pub mod station;
pub mod timesheet;
// P2 Scheduling
pub mod demand_template;
pub mod schedule_run;
pub mod scheduled_shift;
