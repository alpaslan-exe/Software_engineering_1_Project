/** @author Yaseen (P3) */
import { describe, expect, it } from 'vitest';
import { toApiError } from '../src/api/client.js';
import { swapActions } from '../src/lib/swaps.js';
import { homePathFor, MENU } from '../src/lib/roles.js';

describe('toApiError (doc §4 error body)', () => {
  it('reads code, message and details from { error: {...} }', () => {
    const e = toApiError(409, { error: { code: 'OVER_HOUR_CAP', message: 'cap 32 h', details: { capHours: 32 } } });
    expect([e.status, e.code, e.message, e.details.capHours]).toEqual([409, 'OVER_HOUR_CAP', 'cap 32 h', 32]);
  });
  it('falls back safely on a non-JSON error', () => {
    const e = toApiError(502, null);
    expect(e.code).toBe('UNKNOWN');
    expect(e.message).toContain('502');
  });
});

describe('swapActions (FR-4.2, FR-4.4)', () => {
  it('counterpart accepts or declines while pending', () => expect(swapActions('incoming', 'pending')).toEqual(['accept', 'decline']));
  it('either side can cancel after acceptance', () => {
    expect(swapActions('incoming', 'accepted')).toEqual(['cancel']);
    expect(swapActions('outgoing', 'accepted')).toEqual(['cancel']);
  });
  it('requester can cancel while pending', () => expect(swapActions('outgoing', 'pending')).toEqual(['cancel']));
  it('no actions once decided', () => {
    for (const s of ['approved', 'denied', 'declined', 'canceled', 'stale']) {
      expect(swapActions('incoming', s)).toEqual([]);
      expect(swapActions('outgoing', s)).toEqual([]);
    }
  });
});

describe('role menus (doc §7)', () => {
  it('lands each role on its home screen', () => {
    expect([homePathFor('worker'), homePathFor('supervisor'), homePathFor('manager')]).toEqual(['/home', '/queue', '/builder']);
  });
  it('worker menu has the 6 worker screens', () => expect(MENU.worker).toHaveLength(6));
});
