//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! Rebuild when a migration is added or changed, so `sqlx::migrate!()` always
//! embeds the current set.

fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
