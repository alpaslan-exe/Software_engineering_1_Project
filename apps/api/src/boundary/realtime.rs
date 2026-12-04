//! Author: Daniel Skliarov (P1 Clock & Roster)
//!
//! Realtime boundary: the in-process [`Hub`] and the `GET /api/ws` WebSocket
//! endpoint (ARCHITECTURE §6, NFR-2.2). It is the server side of `LiveRosterUI`.
//!
//! - Other parts call `state.hub.publish(Room, Event)` **after** their
//!   transaction commits. Publishing to a room nobody listens to is a no-op.
//! - A browser opens one socket per tab and sends
//!   `{"type":"subscribe","room":"floor:global"}`. The server checks the room
//!   against the session's role and user ID before joining it (F 6.2).
//! - Every event reaches the browser as `{"room":…,"type":…,"data":{…}}`.
//!   Events only tell screens to refresh; notifications stay email (IR-3.1).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use axum::{
    extract::{
        ws::{Message, WebSocket},
        State, WebSocketUpgrade,
    },
    response::Response,
    routing::get,
    Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::{
    sync::{broadcast, mpsc},
    task::JoinHandle,
};

use crate::{
    boundary::http::extract::{CurrentUser, Role},
    state::AppState,
};

/// How many unread events one room keeps per listener before the oldest are
/// dropped. Screens refetch on any event, so losing old ones is harmless.
const ROOM_CAPACITY: usize = 64;

/// A realtime room (ARCHITECTURE §6).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Room {
    /// `floor:global`: clock-ins and clock-outs (Live Roster).
    FloorGlobal,
    /// `schedule`: runs generated or published, open shifts claimed, shifts reassigned.
    Schedule,
    /// `user:<userId>`: refreshes for one logged-in user.
    User(i64),
    /// `role:supervisor`: the Supervisor Queue changed.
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

    /// Parses a wire name (`floor:global`, `user:42`, …). `None` for anything else.
    pub fn parse(name: &str) -> Option<Room> {
        match name {
            "floor:global" => Some(Room::FloorGlobal),
            "schedule" => Some(Room::Schedule),
            "role:supervisor" => Some(Room::RoleSupervisor),
            _ => name
                .strip_prefix("user:")
                .and_then(|id| id.parse::<i64>().ok())
                .map(Room::User),
        }
    }

    /// Room auth (F 6.2): may this logged-in user join the room?
    ///
    /// `floor:global` and `schedule`: anyone logged in. `user:<id>`: only that
    /// user. `role:supervisor`: Supervisors and Managers.
    pub fn allows(&self, user: &CurrentUser) -> bool {
        match self {
            Room::FloorGlobal | Room::Schedule => true,
            Room::User(id) => *id == user.user_id,
            Room::RoleSupervisor => matches!(user.role, Role::Supervisor | Role::Manager),
        }
    }
}

/// One event pushed to a room: `{"room": …, "type": …, "data": {…}}`.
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

/// In-process realtime hub: one broadcast channel per room, created the first
/// time someone subscribes. Cheap to clone; every clone shares the same rooms.
#[derive(Clone, Default)]
pub struct Hub {
    rooms: Arc<Mutex<HashMap<Room, broadcast::Sender<String>>>>,
}

impl Hub {
    pub fn new() -> Self {
        Self::default()
    }

    /// Publishes `event` to `room`. No-op when nobody is listening.
    /// Call it only after the database transaction has committed.
    pub fn publish(&self, room: Room, event: Event) {
        let message = json!({ "room": room.name(), "type": event.kind, "data": event.data });
        let rooms = self.rooms.lock().expect("hub lock poisoned");
        if let Some(sender) = rooms.get(&room) {
            // An error only means every listener has gone away: nothing to do.
            let _ = sender.send(message.to_string());
        }
        tracing::debug!(room = %room.name(), kind = %event.kind, "hub publish");
    }

    /// Joins `room` and returns a receiver of its serialized events.
    pub fn subscribe(&self, room: &Room) -> broadcast::Receiver<String> {
        let mut rooms = self.rooms.lock().expect("hub lock poisoned");
        rooms
            .entry(room.clone())
            .or_insert_with(|| broadcast::channel(ROOM_CAPACITY).0)
            .subscribe()
    }
}

/// Routes of this boundary, relative to `/api`.
pub fn routes() -> Router<AppState> {
    Router::new().route("/ws", get(ws_handler))
}

/// `GET /api/ws`: upgrades to a WebSocket. Requires a session (401 otherwise).
async fn ws_handler(
    State(state): State<AppState>,
    user: CurrentUser,
    upgrade: WebSocketUpgrade,
) -> Response {
    let hub = state.hub.clone();
    upgrade.on_upgrade(move |socket| handle_socket(socket, hub, user))
}

/// A message from the browser.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum ClientMessage {
    Subscribe { room: String },
    Unsubscribe { room: String },
}

/// Runs one socket: reads subscribe / unsubscribe messages and forwards the
/// events of every joined room until the browser disconnects.
async fn handle_socket(mut socket: WebSocket, hub: Hub, user: CurrentUser) {
    // Every joined room has a small task that copies its events into `out`.
    let (out_tx, mut out_rx) = mpsc::channel::<String>(ROOM_CAPACITY);
    let mut joined: HashMap<Room, JoinHandle<()>> = HashMap::new();

    loop {
        tokio::select! {
            incoming = socket.recv() => {
                let Some(Ok(message)) = incoming else { break };
                let reply = match message {
                    Message::Text(text) => {
                        handle_client_message(&text, &hub, &user, &out_tx, &mut joined)
                    }
                    Message::Close(_) => break,
                    _ => None, // pings are answered automatically; binary is ignored
                };
                if let Some(reply) = reply {
                    if socket.send(Message::Text(reply)).await.is_err() {
                        break;
                    }
                }
            }
            Some(event) = out_rx.recv() => {
                if socket.send(Message::Text(event)).await.is_err() {
                    break;
                }
            }
        }
    }

    for task in joined.into_values() {
        task.abort();
    }
}

/// Applies one browser message and returns the reply to send back, if any.
fn handle_client_message(
    text: &str,
    hub: &Hub,
    user: &CurrentUser,
    out_tx: &mpsc::Sender<String>,
    joined: &mut HashMap<Room, JoinHandle<()>>,
) -> Option<String> {
    let error = |code: &str, room: Option<&str>| {
        Some(json!({ "type": "error", "code": code, "room": room }).to_string())
    };
    let Ok(message) = serde_json::from_str::<ClientMessage>(text) else {
        return error("BAD_MESSAGE", None);
    };
    match message {
        ClientMessage::Subscribe { room: name } => {
            let Some(room) = Room::parse(&name) else {
                return error("UNKNOWN_ROOM", Some(&name));
            };
            if !room.allows(user) {
                return error("NOT_AUTHORIZED", Some(&name));
            }
            joined
                .entry(room)
                .or_insert_with_key(|room| forward(hub.subscribe(room), out_tx.clone()));
            Some(json!({ "type": "subscribed", "room": name }).to_string())
        }
        ClientMessage::Unsubscribe { room: name } => {
            if let Some(task) = Room::parse(&name).and_then(|room| joined.remove(&room)) {
                task.abort();
            }
            Some(json!({ "type": "unsubscribed", "room": name }).to_string())
        }
    }
}

/// Copies every event of one room into the socket's outgoing queue.
fn forward(mut events: broadcast::Receiver<String>, out: mpsc::Sender<String>) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    if out.send(event).await.is_err() {
                        break; // the socket closed
                    }
                }
                // Fell behind: older events were dropped. Screens refetch anyway.
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(user_id: i64, role: Role) -> CurrentUser {
        CurrentUser {
            user_id,
            username: format!("u{user_id}"),
            role,
            worker_id: None,
        }
    }

    #[test]
    fn room_names_round_trip() {
        for room in [
            Room::FloorGlobal,
            Room::Schedule,
            Room::User(42),
            Room::RoleSupervisor,
        ] {
            assert_eq!(Room::parse(&room.name()), Some(room));
        }
    }

    #[test]
    fn unknown_room_names_are_rejected() {
        for name in [
            "",
            "floor",
            "user:",
            "user:abc",
            "role:manager",
            "FLOOR:GLOBAL",
        ] {
            assert_eq!(Room::parse(name), None, "{name:?}");
        }
    }

    #[test]
    fn room_auth_follows_role_and_user() {
        let worker = user(7, Role::Worker);
        let supervisor = user(8, Role::Supervisor);
        let manager = user(9, Role::Manager);

        assert!(Room::FloorGlobal.allows(&worker));
        assert!(Room::Schedule.allows(&worker));
        assert!(Room::User(7).allows(&worker));
        assert!(!Room::User(8).allows(&worker));
        assert!(!Room::RoleSupervisor.allows(&worker));
        assert!(Room::RoleSupervisor.allows(&supervisor));
        assert!(Room::RoleSupervisor.allows(&manager));
    }

    #[test]
    fn publish_without_listeners_is_a_no_op() {
        Hub::new().publish(Room::Schedule, Event::new("run.published", json!({})));
    }

    #[tokio::test]
    async fn subscribers_receive_events_of_their_room_only() {
        let hub = Hub::new();
        let mut floor = hub.subscribe(&Room::FloorGlobal);
        let mut schedule = hub.subscribe(&Room::Schedule);

        hub.publish(
            Room::FloorGlobal,
            Event::new("shift.clocked_in", json!({ "shiftId": 1 })),
        );

        let message: Value = serde_json::from_str(&floor.recv().await.unwrap()).unwrap();
        assert_eq!(
            message,
            json!({ "room": "floor:global", "type": "shift.clocked_in", "data": { "shiftId": 1 } })
        );
        assert!(schedule.try_recv().is_err());
    }

    #[tokio::test]
    async fn subscribe_checks_room_auth() {
        let hub = Hub::new();
        let (out_tx, _out_rx) = mpsc::channel(8);
        let mut joined = HashMap::new();
        let worker = user(7, Role::Worker);

        let reply = |text: &str, joined: &mut HashMap<Room, JoinHandle<()>>| {
            let raw = handle_client_message(text, &hub, &worker, &out_tx, joined).unwrap();
            serde_json::from_str::<Value>(&raw).unwrap()
        };

        let ok = reply(r#"{"type":"subscribe","room":"floor:global"}"#, &mut joined);
        assert_eq!(ok["type"], "subscribed");

        let denied = reply(
            r#"{"type":"subscribe","room":"role:supervisor"}"#,
            &mut joined,
        );
        assert_eq!(denied["code"], "NOT_AUTHORIZED");

        let other_user = reply(r#"{"type":"subscribe","room":"user:8"}"#, &mut joined);
        assert_eq!(other_user["code"], "NOT_AUTHORIZED");

        let unknown = reply(r#"{"type":"subscribe","room":"lobby"}"#, &mut joined);
        assert_eq!(unknown["code"], "UNKNOWN_ROOM");

        let garbage = reply("not json", &mut joined);
        assert_eq!(garbage["code"], "BAD_MESSAGE");

        assert_eq!(joined.len(), 1);
        reply(
            r#"{"type":"unsubscribe","room":"floor:global"}"#,
            &mut joined,
        );
        assert!(joined.is_empty());
    }

    #[tokio::test]
    async fn joined_room_events_reach_the_socket_queue() {
        let hub = Hub::new();
        let (out_tx, mut out_rx) = mpsc::channel(8);
        let mut joined = HashMap::new();
        let supervisor = user(8, Role::Supervisor);

        handle_client_message(
            r#"{"type":"subscribe","room":"role:supervisor"}"#,
            &hub,
            &supervisor,
            &out_tx,
            &mut joined,
        );
        hub.publish(
            Room::RoleSupervisor,
            Event::new("queue.changed", json!({ "kind": "swap", "id": 3 })),
        );

        let message: Value = serde_json::from_str(&out_rx.recv().await.unwrap()).unwrap();
        assert_eq!(message["type"], "queue.changed");
        assert_eq!(message["data"]["id"], 3);
    }
}
