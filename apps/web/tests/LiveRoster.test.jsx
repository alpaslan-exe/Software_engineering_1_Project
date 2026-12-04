/** @author Daniel Skliarov (P1) */
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import LiveRoster from '../src/pages/LiveRoster.jsx';
import { api } from '../src/api/client.js';
import { useRoom } from '../src/api/realtime.js';
import { useAuth } from '../src/auth/AuthContext.jsx';
import { apiError } from './p4-test-utils.js';

vi.mock('../src/api/client.js', () => ({ api: { get: vi.fn(), post: vi.fn() } }));
vi.mock('../src/api/realtime.js', () => ({ useRoom: vi.fn() }));
vi.mock('../src/auth/AuthContext.jsx', () => ({ useAuth: vi.fn() }));

const ana = {
  shiftId: 5, workerId: 1, firstName: 'Ana', lastName: 'Lopez', stationId: 3,
  stationName: 'Packing', clockIn: new Date(Date.now() - 90 * 60_000).toISOString(), isLate: true, isWalkIn: false,
};
const roster = { onFloor: [ana], counts: { onFloor: 1, openShiftsUnclaimed: 2, missedToday: 1 } };

describe('LiveRoster (IR-1.7, UC-14, UC-15)', () => {
  beforeEach(() => {
    vi.mocked(api.get).mockReset().mockResolvedValue(roster);
    vi.mocked(api.post).mockReset();
    vi.mocked(useRoom).mockReset();
    vi.mocked(useAuth).mockReturnValue({ user: { id: 7, role: 'supervisor' } });
  });

  it('shows who is on the floor and the three counts (FR-6.1, FR-6.2)', async () => {
    render(<LiveRoster />);
    expect(await screen.findByText('Ana Lopez')).toBeInTheDocument();
    expect(screen.getByText('Packing')).toBeInTheDocument();
    expect(screen.getByText('1 h 30 min')).toBeInTheDocument();
    expect(screen.getByTestId('count-on-floor')).toHaveTextContent('1');
    expect(screen.getByTestId('count-open')).toHaveTextContent('2');
    expect(screen.getByTestId('count-missed')).toHaveTextContent('1');
    expect(api.get).toHaveBeenCalledWith('/roster');
  });

  it('refetches when a clock event arrives on floor:global (NFR-2.2)', async () => {
    render(<LiveRoster />);
    await screen.findByText('Ana Lopez');
    const call = vi.mocked(useRoom).mock.calls.find(([room]) => room === 'floor:global');
    expect(call).toBeTruthy();
    const before = vi.mocked(api.get).mock.calls.length;
    call[1]({ room: 'floor:global', type: 'shift.clocked_in', data: {} });
    expect(vi.mocked(api.get).mock.calls.length).toBe(before + 1);
  });

  it('lets a supervisor force a clock-out with a reason (FR-2.3)', async () => {
    vi.mocked(api.post).mockResolvedValue({ id: 5, closeKind: 'forced' });
    render(<LiveRoster />);
    await userEvent.click(await screen.findByRole('button', { name: 'Force clock-out Ana Lopez' }));
    const confirm = screen.getByRole('button', { name: 'Clock out now' });
    expect(confirm).toBeDisabled(); // reason required
    await userEvent.type(screen.getByLabelText('Reason (required)'), 'Forgot to tap out');
    await userEvent.click(confirm);
    expect(api.post).toHaveBeenCalledWith('/shifts/5/force-close', { reason: 'Forgot to tap out' });
    expect(await screen.findByRole('status')).toHaveTextContent('Ana Lopez was clocked out.');
  });

  it('shows the server error when the shift was already closed', async () => {
    vi.mocked(api.post).mockRejectedValue(apiError(409, 'SHIFT_NOT_OPEN', 'This worker has already clocked out.'));
    render(<LiveRoster />);
    await userEvent.click(await screen.findByRole('button', { name: 'Force clock-out Ana Lopez' }));
    await userEvent.type(screen.getByLabelText('Reason (required)'), 'x');
    await userEvent.click(screen.getByRole('button', { name: 'Clock out now' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('already clocked out');
  });

  it('does not offer force clock-out to managers', async () => {
    vi.mocked(useAuth).mockReturnValue({ user: { id: 8, role: 'manager' } });
    render(<LiveRoster />);
    await screen.findByText('Ana Lopez');
    expect(screen.queryByRole('button', { name: /Force clock-out/ })).not.toBeInTheDocument();
  });
});
