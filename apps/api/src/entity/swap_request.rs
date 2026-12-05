//! Author: Yaseen (P3 Worker self-service & swaps)
//! Entity: SwapRequest (table `swap_requests`, FR-4). Plain SQL, no sqlx macros.
//! States: pending -> accepted -> approved / denied; also declined, canceled, stale.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgConnection;

/// Columns the controller needs while it holds a row lock.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SwapCore {
    pub id: i64,
    pub requester_worker_id: i64,
    pub counterpart_worker_id: i64,
    pub offered_shift_id: i64,
    pub wanted_shift_id: i64,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShiftRef {
    pub id: i64,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub station_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonRef {
    pub worker_id: i64,
    pub name: String,
}

/// JSON shape of a swap: `{ id, state, offered, wanted, requester, counterpart, createdAt, denyReason }`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwapView {
    pub id: i64,
    pub state: String,
    pub offered: ShiftRef,
    pub wanted: ShiftRef,
    pub requester: PersonRef,
    pub counterpart: PersonRef,
    pub created_at: DateTime<Utc>,
    pub deny_reason: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct SwapRow {
    id: i64,
    state: String,
    deny_reason: Option<String>,
    created_at: DateTime<Utc>,
    requester_worker_id: i64,
    counterpart_worker_id: i64,
    requester_name: String,
    counterpart_name: String,
    offered_shift_id: i64,
    offered_starts_at: DateTime<Utc>,
    offered_ends_at: DateTime<Utc>,
    offered_station: String,
    wanted_shift_id: i64,
    wanted_starts_at: DateTime<Utc>,
    wanted_ends_at: DateTime<Utc>,
    wanted_station: String,
}

impl From<SwapRow> for SwapView {
    fn from(r: SwapRow) -> Self {
        SwapView {
            id: r.id,
            state: r.state,
            offered: ShiftRef {
                id: r.offered_shift_id,
                starts_at: r.offered_starts_at,
                ends_at: r.offered_ends_at,
                station_name: r.offered_station,
            },
            wanted: ShiftRef {
                id: r.wanted_shift_id,
                starts_at: r.wanted_starts_at,
                ends_at: r.wanted_ends_at,
                station_name: r.wanted_station,
            },
            requester: PersonRef {
                worker_id: r.requester_worker_id,
                name: r.requester_name,
            },
            counterpart: PersonRef {
                worker_id: r.counterpart_worker_id,
                name: r.counterpart_name,
            },
            created_at: r.created_at,
            deny_reason: r.deny_reason,
        }
    }
}

const VIEW_SELECT: &str = "SELECT sr.id, sr.state, sr.deny_reason, sr.created_at, \
    sr.requester_worker_id, sr.counterpart_worker_id, \
    rq.first_name || ' ' || rq.last_name AS requester_name, \
    cp.first_name || ' ' || cp.last_name AS counterpart_name, \
    sr.offered_shift_id, os.starts_at AS offered_starts_at, os.ends_at AS offered_ends_at, ost.name AS offered_station, \
    sr.wanted_shift_id, ws.starts_at AS wanted_starts_at, ws.ends_at AS wanted_ends_at, wst.name AS wanted_station \
    FROM swap_requests sr \
    JOIN workers rq ON rq.id = sr.requester_worker_id \
    JOIN workers cp ON cp.id = sr.counterpart_worker_id \
    JOIN scheduled_shifts os ON os.id = sr.offered_shift_id \
    JOIN stations ost ON ost.id = os.station_id \
    JOIN scheduled_shifts ws ON ws.id = sr.wanted_shift_id \
    JOIN stations wst ON wst.id = ws.station_id";

/// One swap with everything the screens show.
pub async fn fetch_view(conn: &mut PgConnection, id: i64) -> Result<Option<SwapView>, sqlx::Error> {
    let sql = format!("{VIEW_SELECT} WHERE sr.id = $1");
    let row: Option<SwapRow> = sqlx::query_as(&sql)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(row.map(Into::into))
}

/// A worker's swaps as `(outgoing, incoming)`, newest first. `only_open` keeps pending + accepted.
pub async fn list_for_worker(
    conn: &mut PgConnection,
    worker_id: i64,
    only_open: bool,
) -> Result<(Vec<SwapView>, Vec<SwapView>), sqlx::Error> {
    let extra = if only_open {
        " AND sr.state IN ('pending','accepted')"
    } else {
        ""
    };
    let out_sql = format!("{VIEW_SELECT} WHERE sr.requester_worker_id = $1{extra} ORDER BY sr.created_at DESC, sr.id DESC LIMIT 100");
    let in_sql = format!("{VIEW_SELECT} WHERE sr.counterpart_worker_id = $1{extra} ORDER BY sr.created_at DESC, sr.id DESC LIMIT 100");
    let outgoing: Vec<SwapRow> = sqlx::query_as(&out_sql)
        .bind(worker_id)
        .fetch_all(&mut *conn)
        .await?;
    let incoming: Vec<SwapRow> = sqlx::query_as(&in_sql)
        .bind(worker_id)
        .fetch_all(&mut *conn)
        .await?;
    Ok((
        outgoing.into_iter().map(Into::into).collect(),
        incoming.into_iter().map(Into::into).collect(),
    ))
}

/// Swaps in one state, oldest first (the supervisor queue uses `accepted`).
pub async fn list_by_state(
    conn: &mut PgConnection,
    state: &str,
) -> Result<Vec<SwapView>, sqlx::Error> {
    let sql = format!("{VIEW_SELECT} WHERE sr.state = $1 ORDER BY sr.created_at, sr.id");
    let rows: Vec<SwapRow> = sqlx::query_as(&sql)
        .bind(state)
        .fetch_all(&mut *conn)
        .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Locks one swap row for the rest of the transaction.
pub async fn lock(conn: &mut PgConnection, id: i64) -> Result<Option<SwapCore>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, requester_worker_id, counterpart_worker_id, offered_shift_id, wanted_shift_id, state \
         FROM swap_requests WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
}

/// Inserts a `pending` swap and returns its id.
pub async fn insert(
    conn: &mut PgConnection,
    requester: i64,
    counterpart: i64,
    offered_shift_id: i64,
    wanted_shift_id: i64,
) -> Result<i64, sqlx::Error> {
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO swap_requests (requester_worker_id, counterpart_worker_id, offered_shift_id, wanted_shift_id) \
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(requester)
    .bind(counterpart)
    .bind(offered_shift_id)
    .bind(wanted_shift_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(id)
}

/// pending -> accepted.
pub async fn mark_accepted(
    conn: &mut PgConnection,
    id: i64,
    now: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE swap_requests SET state = 'accepted', accepted_at = $2 WHERE id = $1")
        .bind(id)
        .bind(now)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Final state (declined / canceled / approved / denied / stale) with optional reason and decider.
pub async fn mark_decided(
    conn: &mut PgConnection,
    id: i64,
    state: &str,
    deny_reason: Option<&str>,
    decided_by: Option<i64>,
    now: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE swap_requests SET state = $2, deny_reason = $3, decided_by = $4, decided_at = $5 WHERE id = $1")
        .bind(id)
        .bind(state)
        .bind(deny_reason)
        .bind(decided_by)
        .bind(now)
        .execute(&mut *conn)
        .await?;
    Ok(())
}
