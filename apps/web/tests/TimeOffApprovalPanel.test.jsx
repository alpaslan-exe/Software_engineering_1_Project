/** @author Alpaslan Arslan (P4) */
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import TimeOffApprovalPanel from '../src/components/TimeOffApprovalPanel.jsx';
import { api } from '../src/api/client.js';
import { useRoom } from '../src/api/realtime.js';
import { apiError } from './p4-test-utils.js';

vi.mock('../src/api/client.js', () => ({ api: { get: vi.fn(), patch: vi.fn() } }));
vi.mock('../src/api/realtime.js', () => ({ useRoom: vi.fn() }));

const ana = { id: 1, workerName: 'Ana Lopez', startDate: '2027-01-10', endDate: '2027-01-11', reason: 'Trip', state: 'pending' };

describe('TimeOffApprovalPanel (IR-1.5, UC-12)', () => {
  beforeEach(() => {
    vi.mocked(api.get).mockReset().mockResolvedValueOnce([ana]).mockResolvedValue([]);
    vi.mocked(api.patch).mockReset();
  });

  it('loads the pending queue', async () => {
    render(<TimeOffApprovalPanel />);
    expect(await screen.findByText('Ana Lopez')).toBeInTheDocument();
    expect(api.get).toHaveBeenCalledWith('/time-off?state=pending');
    expect(screen.getByText('Sun Jan 10 to Mon Jan 11')).toBeInTheDocument();
  });

  it('approves and reports reopened shifts (FR-3.5.1)', async () => {
    vi.mocked(api.patch).mockResolvedValue({ request: { ...ana, state: 'approved' }, reopenedShiftIds: [4, 5] });
    render(<TimeOffApprovalPanel />);
    await userEvent.click(await screen.findByRole('button', { name: 'Approve Ana Lopez' }));
    expect(api.patch).toHaveBeenCalledWith('/time-off/1', { action: 'approve' });
    expect(await screen.findByRole('status')).toHaveTextContent(
      "Approved Ana Lopez's time off. 2 shifts reopened as open shifts.",
    );
    expect(await screen.findByText('No pending time-off requests.')).toBeInTheDocument();
  });

  it('denies a request', async () => {
    vi.mocked(api.patch).mockResolvedValue({ request: { ...ana, state: 'denied' }, reopenedShiftIds: [] });
    render(<TimeOffApprovalPanel />);
    await userEvent.click(await screen.findByRole('button', { name: 'Deny Ana Lopez' }));
    expect(api.patch).toHaveBeenCalledWith('/time-off/1', { action: 'deny' });
    expect(await screen.findByRole('status')).toHaveTextContent("Denied Ana Lopez's time off.");
  });

  it('shows a conflict when someone else decided first', async () => {
    vi.mocked(api.patch).mockRejectedValue(
      apiError(409, 'STATE_CONFLICT', 'This request is already approved and cannot be denied.'),
    );
    render(<TimeOffApprovalPanel />);
    await userEvent.click(await screen.findByRole('button', { name: 'Deny Ana Lopez' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('already approved');
  });

  it('subscribes to the supervisor room and refetches on time-off queue changes', async () => {
    render(<TimeOffApprovalPanel />);
    await screen.findByText('Ana Lopez');
    const [room, onEvent] = vi.mocked(useRoom).mock.calls.at(-1);
    expect(room).toBe('role:supervisor');
    onEvent({ type: 'queue.changed', data: { kind: 'swap', id: 3 } });
    expect(api.get).toHaveBeenCalledTimes(1);
    onEvent({ type: 'queue.changed', data: { kind: 'time_off', id: 9 } });
    expect(api.get).toHaveBeenCalledTimes(2);
  });
});
