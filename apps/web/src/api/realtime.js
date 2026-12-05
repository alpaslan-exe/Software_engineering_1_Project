/** @author Daniel Skliarov (P1). STUB added by P3's web skeleton so the pages that call useRoom()
 * build and run today (Alp's TimeOff page already imports it). Daniel replaces this whole file with
 * the real WebSocket client. Contract used by every page: useRoom(roomName | null, (event) => void),
 * where event = { room, type, data }. Rooms: floor:global, schedule, user:<userId>, role:supervisor.
 */
import { useEffect } from 'react';

export function useRoom(room, onEvent) {
  useEffect(() => {
    // no-op until P1 lands the WebSocket client
  }, [room, onEvent]);
}
