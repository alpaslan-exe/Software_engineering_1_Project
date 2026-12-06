//! Author: Daniel Skliarov (P2 Scheduling)
//!
//! `DemandTemplate` entity (table `demand_templates`) with its `DemandSlot`s
//! (table `demand_slots`): how many workers each station needs, per weekday
//! and time range (FR-5.1). A template applies to the weeks between its
//! effective dates.

use chrono::{Datelike, NaiveDate, NaiveTime, Weekday};
use serde::Serialize;
use sqlx::PgExecutor;

/// One row of `demand_templates`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct DemandTemplate {
    pub id: i64,
    pub name: String,
    pub effective_from: NaiveDate,
    pub effective_to: NaiveDate,
}

/// `GET /api/demand-templates` list item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TemplateSummary {
    pub id: i64,
    pub name: String,
    pub effective_from: NaiveDate,
    pub effective_to: NaiveDate,
    pub slot_count: i64,
}

/// One row of `demand_slots`, with the station code used to sort units.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlot {
    pub id: i64,
    pub station_id: i64,
    #[serde(skip)]
    pub station_code: String,
    /// ISO weekday, 1 = Monday (A6).
    pub weekday: i16,
    #[serde(serialize_with = "hh_mm")]
    pub start_time: NaiveTime,
    #[serde(serialize_with = "hh_mm")]
    pub end_time: NaiveTime,
    pub head_count: i32,
}

/// Times go over the API as `HH:MM` (ARCHITECTURE §4).
fn hh_mm<S: serde::Serializer>(t: &NaiveTime, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&t.format("%H:%M").to_string())
}

impl DemandTemplate {
    /// FR-5.3.4: `week_start` is a Monday inside the effective dates.
    pub fn covers(&self, week_start: NaiveDate) -> bool {
        week_start.weekday() == Weekday::Mon
            && self.effective_from <= week_start
            && week_start <= self.effective_to
    }

    pub async fn find<'e>(
        ex: impl PgExecutor<'e>,
        id: i64,
    ) -> Result<Option<DemandTemplate>, sqlx::Error> {
        sqlx::query_as::<_, DemandTemplate>(
            "SELECT id, name, effective_from, effective_to FROM demand_templates WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(ex)
        .await
    }

    /// Every template with its number of slots, newest effective date first.
    pub async fn list<'e>(ex: impl PgExecutor<'e>) -> Result<Vec<TemplateSummary>, sqlx::Error> {
        sqlx::query_as::<_, TemplateSummary>(
            "SELECT t.id, t.name, t.effective_from, t.effective_to,
                    (SELECT COUNT(*) FROM demand_slots s WHERE s.template_id = t.id) AS slot_count
               FROM demand_templates t
              ORDER BY t.effective_from DESC, t.id",
        )
        .fetch_all(ex)
        .await
    }

    /// The template's slots, by weekday, start time and station code.
    pub async fn slots<'e>(
        ex: impl PgExecutor<'e>,
        template_id: i64,
    ) -> Result<Vec<DemandSlot>, sqlx::Error> {
        sqlx::query_as::<_, DemandSlot>(
            "SELECT s.id, s.station_id, st.code AS station_code, s.weekday,
                    s.start_time, s.end_time, s.head_count
               FROM demand_slots s JOIN stations st ON st.id = s.station_id
              WHERE s.template_id = $1
              ORDER BY s.weekday, s.start_time, st.code, s.id",
        )
        .bind(template_id)
        .fetch_all(ex)
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_only_mondays_inside_the_effective_dates() {
        let t = DemandTemplate {
            id: 1,
            name: "Standard week".into(),
            effective_from: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            effective_to: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        };
        let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap();
        assert!(t.covers(d(12, 7)));
        assert!(!t.covers(d(12, 8)), "a Tuesday");
        assert!(!t.covers(NaiveDate::from_ymd_opt(2027, 1, 4).unwrap()));
    }
}
