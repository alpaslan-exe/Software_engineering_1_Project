/** @author Daniel Skliarov (P1) */
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import ClockKiosk from '../src/pages/ClockKiosk.jsx';
import { KIOSK_KEY_STORAGE } from '../src/lib/kiosk.js';

const json = (status, body) => Promise.resolve(new Response(JSON.stringify(body), { status }));
const KIOSK = { kioskId: 1, stationId: 3, stationCode: 'PACK', stationName: 'Packing' };

/** Routes fetch calls: /kiosk/me, then the badge-tap responses in order. */
function mockServer(...taps) {
  const fetchMock = vi.fn((url) => (url.endsWith('/kiosk/me') ? json(200, KIOSK) : taps.shift()()));
  vi.stubGlobal('fetch', fetchMock);
  return fetchMock;
}

const tapCalls = (fetchMock) => fetchMock.mock.calls.filter(([url]) => url.endsWith('/badge-tap'));

async function scan(badge) {
  await userEvent.type(screen.getByLabelText('Badge'), `${badge}{Enter}`);
}

describe('ClockKiosk (IR-1.1, UC-02, UC-03)', () => {
  beforeEach(() => {
    vi.unstubAllGlobals();
    window.localStorage.setItem(KIOSK_KEY_STORAGE, 'k-123');
  });

  it('shows the station and sends a tap with the kiosk key', async () => {
    const fetchMock = mockServer(() => json(200, { action: 'clock_in', firstName: 'Ana', minutesLate: 7, durationMinutes: null, shiftId: 9 }));
    render(<ClockKiosk />);
    expect(await screen.findByText('Packing')).toBeInTheDocument();
    await scan('B1001');
    expect(await screen.findByText('Welcome, Ana')).toBeInTheDocument();
    expect(screen.getByText('Clocked in, 7 min late.')).toBeInTheDocument();
    const [url, init] = tapCalls(fetchMock)[0];
    expect(url).toBe('/api/kiosk/badge-tap');
    expect(init.headers['X-Kiosk-Key']).toBe('k-123');
    expect(JSON.parse(init.body)).toEqual({ badgeId: 'B1001', stationId: 3 });
  });

  it('re-shows the last message for a repeat tap and records nothing (FR-2.1.7)', async () => {
    const fetchMock = mockServer(() => json(200, { action: 'clock_in', firstName: 'Ana', minutesLate: null, durationMinutes: null, shiftId: 9 }));
    render(<ClockKiosk />);
    await screen.findByText('Packing');
    await scan('B1001');
    await screen.findByText('Welcome, Ana');
    await scan('B1001');
    expect(screen.getByText('Welcome, Ana')).toBeInTheDocument();
    expect(tapCalls(fetchMock)).toHaveLength(1);
  });

  it('lets a different badge interrupt the message (FR-2.1.8)', async () => {
    mockServer(
      () => json(200, { action: 'clock_in', firstName: 'Ana', minutesLate: null, durationMinutes: null, shiftId: 9 }),
      () => json(200, { action: 'clock_out', firstName: 'Bo', minutesLate: null, durationMinutes: 480, shiftId: 4 }),
    );
    render(<ClockKiosk />);
    await screen.findByText('Packing');
    await scan('B1001');
    await screen.findByText('Welcome, Ana');
    await scan('B1002');
    expect(await screen.findByText('Goodbye, Bo')).toBeInTheDocument();
    expect(screen.getByText('Clocked out. Shift length 8 h.')).toBeInTheDocument();
  });

  it('shows "Unknown badge" (FR-2.1.1)', async () => {
    mockServer(() => json(404, { error: { code: 'UNKNOWN_BADGE', message: 'Unknown badge' } }));
    render(<ClockKiosk />);
    await screen.findByText('Packing');
    await scan('B9999');
    expect(await screen.findByText('Unknown badge')).toBeInTheDocument();
  });

  it('echoes the badge while it is typed and clears it on Enter', async () => {
    mockServer(() => json(200, { action: 'clock_in', firstName: 'Ana', minutesLate: null, durationMinutes: null, shiftId: 9 }));
    render(<ClockKiosk />);
    await screen.findByText('Packing');
    await userEvent.type(screen.getByLabelText('Badge'), 'B10');
    expect(screen.getByTestId('kiosk-typed')).toHaveTextContent('Badge: B10');
    await userEvent.type(screen.getByLabelText('Badge'), '01{Enter}');
    expect(await screen.findByText('Welcome, Ana')).toBeInTheDocument();
    expect(screen.getByTestId('kiosk-typed')).not.toHaveTextContent('Badge:');
  });

  it('asks for a kiosk key when the stored one is rejected (NFR-4.5)', async () => {
    vi.stubGlobal('fetch', vi.fn(() => json(401, { error: { code: 'INVALID_KIOSK_KEY', message: 'Invalid kiosk key' } })));
    render(<ClockKiosk />);
    expect(await screen.findByText('This kiosk key is not valid.')).toBeInTheDocument();
    expect(screen.getByLabelText('Kiosk key')).toBeInTheDocument();
  });
});
