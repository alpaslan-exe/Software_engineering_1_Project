/** @author Daniel Skliarov (P1) */
import { describe, expect, it } from 'vitest';
import { errorMessageFor, formatDuration, isRepeatTap, messageFor } from '../src/lib/kiosk.js';

describe('isRepeatTap (FR-2.1.7)', () => {
  const last = { badgeId: 'B1001', at: 1_000_000, message: {} };
  it('is a repeat for the same badge within 60 s', () => {
    expect(isRepeatTap(last, 'B1001', 1_000_000 + 59_999)).toBe(true);
  });
  it('is not a repeat at exactly 60 s', () => {
    expect(isRepeatTap(last, 'B1001', 1_000_000 + 60_000)).toBe(false);
  });
  it('is not a repeat for a different badge (FR-2.1.8)', () => {
    expect(isRepeatTap(last, 'B1002', 1_000_000 + 1_000)).toBe(false);
  });
  it('is not a repeat when nothing was tapped yet', () => {
    expect(isRepeatTap(null, 'B1001', 0)).toBe(false);
  });
});

describe('kiosk messages', () => {
  it('welcomes, with minutes late when late (FR-2.1.6)', () => {
    expect(messageFor({ action: 'clock_in', firstName: 'Ana', minutesLate: 7 })).toEqual({
      kind: 'in', title: 'Welcome, Ana', detail: 'Clocked in, 7 min late.',
    });
    expect(messageFor({ action: 'clock_in', firstName: 'Ana', minutesLate: null }).detail).toBe('Clocked in.');
  });
  it('says goodbye with the shift length (FR-2.2.2)', () => {
    expect(messageFor({ action: 'clock_out', firstName: 'Ana', durationMinutes: 474 })).toEqual({
      kind: 'out', title: 'Goodbye, Ana', detail: 'Clocked out. Shift length 7 h 54 min.',
    });
  });
  it('formats durations', () => {
    expect([formatDuration(45), formatDuration(60), formatDuration(475)]).toEqual(['45 min', '1 h', '7 h 55 min']);
  });
  it('shows "Unknown badge" for an unknown badge (FR-2.1.1)', () => {
    expect(errorMessageFor({ code: 'UNKNOWN_BADGE' }).title).toBe('Unknown badge');
  });
});
