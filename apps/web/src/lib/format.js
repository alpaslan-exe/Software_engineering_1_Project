/** @author Yaseen (P3) */
// Server instants are ISO UTC (doc §4). Shown in the browser's local zone.
export const fmtDate = (iso) =>
  new Date(iso).toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' });
export const fmtTime = (iso) =>
  new Date(iso).toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' });
export const fmtRange = (s) => `${fmtDate(s.startsAt)}, ${fmtTime(s.startsAt)} – ${fmtTime(s.endsAt)}`;
export const fmtHours = (minutes) => `${(minutes / 60).toFixed(1)} h`;
export const WEEKDAYS = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday']; // ISO 1-7 (A6)
