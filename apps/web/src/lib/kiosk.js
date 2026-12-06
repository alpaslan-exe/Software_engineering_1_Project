/** @author Daniel Skliarov (P1)
 * Clock Kiosk rules that do not need the server (ClockKioskUI, IR-1.1):
 * the 60-second repeat-tap guard (FR-2.1.7) and the message text (FR-2.1.6, FR-2.2.2).
 */

/** localStorage key holding this kiosk's key (NFR-4.5). */
export const KIOSK_KEY_STORAGE = 'shiftdeck.kioskKey';
/** A repeat tap of the same badge within this window records nothing (FR-2.1.7). */
export const REPEAT_WINDOW_MS = 60_000;
/** How long a message stays on screen before the prompt returns. */
export const MESSAGE_MS = 5_000;

/**
 * isRepeatTap(last, badgeId, nowMs): true when `badgeId` was the last badge
 * tapped and that tap was less than 60 s ago. `last` = { badgeId, at, message } | null.
 */
export function isRepeatTap(last, badgeId, nowMs) {
  return Boolean(last) && last.badgeId === badgeId && nowMs - last.at < REPEAT_WINDOW_MS;
}

/** "7 h 54 min", "45 min". */
export function formatDuration(minutes) {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h === 0) return `${m} min`;
  return m === 0 ? `${h} h` : `${h} h ${m} min`;
}

/** The message for a successful tap: { kind: 'in' | 'out', title, detail }. */
export function messageFor(result) {
  if (result.action === 'clock_out') {
    return {
      kind: 'out',
      title: `Goodbye, ${result.firstName}`,
      detail: `Clocked out. Shift length ${formatDuration(result.durationMinutes ?? 0)}.`,
    };
  }
  return {
    kind: 'in',
    title: `Welcome, ${result.firstName}`,
    detail: result.minutesLate ? `Clocked in, ${result.minutesLate} min late.` : 'Clocked in.',
  };
}

/** The message for a failed tap. */
export function errorMessageFor(error) {
  if (error?.code === 'UNKNOWN_BADGE') {
    return { kind: 'error', title: 'Unknown badge', detail: 'Please see your supervisor.' };
  }
  if (error?.code === 'NETWORK') {
    return { kind: 'error', title: 'Cannot reach the server', detail: 'Please tap again.' };
  }
  return { kind: 'error', title: 'Tap not recorded', detail: error?.message || 'Please tap again.' };
}
