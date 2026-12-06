//! «control» classes: one file per control class (report 8.1).

// P4 Accounts, platform & time off
pub mod account_controller;
pub mod auth_controller;
pub mod time_off_controller;
// P3 Worker self-service & swaps
pub mod availability_controller;
pub mod p3_glue;
pub mod shift_claim_controller;
pub mod swap_controller;
// P1 Clock & Roster
pub mod clock_controller;
pub mod roster_controller;
pub mod timesheet_controller;
// P2 Scheduling
pub mod generator;
pub mod schedule_controller;
