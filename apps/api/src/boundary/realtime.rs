//! Owner: P1 Clock & Roster (Daniel). Stub added by the P4 skeleton so every part
//! can build against the section 8 interface; P1 replaces the body with the real
//! hub and the `/api/ws` endpoint.
//!
//! Interface (ARCHITECTURE §8): `state.hub.publish(Room, Event)`, a no-op when
//! nobody listens. Call it only after the transaction commits.

use serde_json::Value;

/// A realtime room (ARCHITECTURE §6).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Room {
    /// `floor:global`
    FloorGlobal,
    /// `schedule`
    Schedule,
    /// `user:<userId>`
    User(i64),
    /// `role:supervisor`
    RoleSupervisor,
}

impl Room {
    /// The wire name of the room, e.g. `user:42`.
    pub fn name(&self) -> String {
        match self {
            Room::FloorGlobal => "floor:global".into(),
            Room::Schedule => "schedule".into(),
            Room::User(id) => format!("user:{id}"),
            Room::RoleSupervisor => "role:supervisor".into(),
        }
    }
}

/// One event pushed to a room: `{"room": ..., "type": ..., "data": {...}}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub kind: String,
    pub data: Value,
}

impl Event {
    pub fn new(kind: impl Into<String>, data: Value) -> Self {
        Self {
            kind: kind.into(),
            data,
        }
    }
}

/// In-process realtime hub. Stub: publishing is a no-op until P1 lands the hub.
#[derive(Clone, Default)]
pub struct Hub;

impl Hub {
    pub fn new() -> Self {
        Self
    }

    /// Publishes `event` to `room`. No-op when nobody is listening.
    pub fn publish(&self, room: Room, event: Event) {
        tracing::debug!(room = %room.name(), kind = %event.kind, "hub publish (stub)");
    }
}
