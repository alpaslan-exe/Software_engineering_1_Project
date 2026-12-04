/**
 * @author Daniel Skliarov (P1 Clock & Roster)
 *
 * Realtime client (ARCHITECTURE §6): one shared WebSocket per browser tab to
 * `/api/ws`, shared by every screen that calls `useRoom`.
 *
 * Usage in a page:
 *
 *   useRoom("floor:global", (event) => {
 *     // event = { room, type, data }, e.g. type "shift.clocked_in"
 *     refetchRoster();
 *   });
 *
 * - Events only tell a screen to refresh; it then refetches over REST.
 * - The socket reconnects with back-off (1 s, 2 s, 4 s … up to 10 s) and
 *   re-joins every room, so a dropped connection never needs a page reload.
 * - The session cookie is sent automatically, so `/api/ws` knows who you are.
 *   Room auth is checked on the server; a refused join logs a warning.
 */
import { useEffect, useRef } from "react";

/** room name -> Set of listener functions */
const listeners = new Map();
let socket = null;
let retryDelayMs = 1000;
let retryTimer = null;

function socketUrl() {
  const scheme = window.location.protocol === "https:" ? "wss" : "ws";
  return `${scheme}://${window.location.host}/api/ws`;
}

function send(message) {
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify(message));
  }
}

function connect() {
  if (socket || listeners.size === 0) return;
  socket = new WebSocket(socketUrl());

  socket.addEventListener("open", () => {
    retryDelayMs = 1000;
    for (const room of listeners.keys()) send({ type: "subscribe", room });
  });

  socket.addEventListener("message", (message) => {
    let event;
    try {
      event = JSON.parse(message.data);
    } catch {
      return;
    }
    if (event.type === "error") {
      console.warn(`[realtime] ${event.code}${event.room ? ` for ${event.room}` : ""}`);
      return;
    }
    if (event.type === "subscribed" || event.type === "unsubscribed") return;
    for (const listener of listeners.get(event.room) ?? []) listener(event);
  });

  socket.addEventListener("close", () => {
    socket = null;
    if (listeners.size === 0) return; // nobody is listening any more
    clearTimeout(retryTimer);
    retryTimer = setTimeout(connect, retryDelayMs);
    retryDelayMs = Math.min(retryDelayMs * 2, 10000);
  });
}

/** Joins `room`; returns a function that leaves it again. */
export function subscribe(room, listener) {
  let set = listeners.get(room);
  if (!set) {
    set = new Set();
    listeners.set(room, set);
    send({ type: "subscribe", room });
  }
  set.add(listener);
  connect();

  return () => {
    set.delete(listener);
    if (set.size === 0) {
      listeners.delete(room);
      send({ type: "unsubscribe", room });
    }
    if (listeners.size === 0 && socket) {
      socket.close();
      socket = null;
    }
  };
}

/**
 * React hook: calls `onEvent(event)` for every event in `room` while the
 * component is on screen. Pass `null` as the room to listen to nothing.
 */
export function useRoom(room, onEvent) {
  // Keep the latest callback without re-subscribing on every render.
  const callback = useRef(onEvent);
  callback.current = onEvent;

  useEffect(() => {
    if (!room) return undefined;
    return subscribe(room, (event) => callback.current(event));
  }, [room]);
}
