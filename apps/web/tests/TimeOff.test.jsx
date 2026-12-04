/** @author Alpaslan Arslan (P4) */
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import TimeOff from '../src/pages/TimeOff.jsx';
import { api } from '../src/api/client.js';
import { apiError } from './p4-test-utils.js';

vi.mock('../src/api/client.js', () => ({ api: { get: vi.fn(), post: vi.fn(), patch: vi.fn() } }));
vi.mock('../src/api/realtime.js', () => ({ useRoom: vi.fn() }));
vi.mock('../src/auth/AuthContext.jsx', () => ({ useAuth: () => ({ user: { id: 7 } }) }));

const pending = { id: 1, startDate: '2027-01-10', endDate: '2027-01-12', reason: 'Trip', state: 'pending' };
const denied = { id: 2, startDate: '2027-02-01', endDate: '2027-02-01', reason: '', state: 'denied' };

describe('TimeOff (IR-1.12, UC-11)', () => {
  beforeEach(() => {
    vi.mocked(api.get).mockReset().mockResolvedValue([pending, denied]);
    vi.mocked(api.post).mockReset();
    vi.mocked(api.patch).mockReset();
  });

  it('lists the worker\'s requests with status and Cancel only on pending ones', async () => {
    render(<TimeOff />);
    expect(await screen.findByText('Sun Jan 10 to Tue Jan 12')).toBeInTheDocument();
    expect(screen.getByText('Mon Feb 1')).toBeInTheDocument();
    expect(screen.getAllByRole('button', { name: /^Cancel request/ })).toHaveLength(1);
    expect(screen.getByText('denied')).toBeInTheDocument();
  });

  it('rejects an end date before the start date without calling the API (FR-3.4.1)', async () => {
    const { container } = render(<TimeOff />);
    await screen.findByText('Sun Jan 10 to Tue Jan 12');
    await userEvent.type(container.querySelector('input[name=startDate]'), '2027-03-10');
    await userEvent.type(container.querySelector('input[name=endDate]'), '2027-03-09');
    await userEvent.click(screen.getByRole('button', { name: 'Submit request' }));
    expect(screen.getByRole('alert')).toHaveTextContent('The end date is before the start date.');
    expect(api.post).not.toHaveBeenCalled();
  });

  it('submits a request and reloads the list (FR-3.4)', async () => {
    vi.mocked(api.post).mockResolvedValue({ id: 3 });
    const { container } = render(<TimeOff />);
    await screen.findByText('Sun Jan 10 to Tue Jan 12');
    await userEvent.type(container.querySelector('input[name=startDate]'), '2027-03-10');
    await userEvent.type(container.querySelector('input[name=endDate]'), '2027-03-10');
    await userEvent.type(screen.getByLabelText('Reason'), 'Doctor');
    await userEvent.click(screen.getByRole('button', { name: 'Submit request' }));
    expect(api.post).toHaveBeenCalledWith('/time-off', { startDate: '2027-03-10', endDate: '2027-03-10', reason: 'Doctor' });
    expect(await screen.findByRole('status')).toHaveTextContent('Request sent');
    expect(api.get).toHaveBeenCalledTimes(2);
  });

  it('cancels a pending request (FR-3.8) and shows server errors', async () => {
    vi.mocked(api.patch).mockResolvedValueOnce({}).mockRejectedValueOnce(
      apiError(409, 'STATE_CONFLICT', 'This request is already approved and cannot be canceled.'),
    );
    render(<TimeOff />);
    const cancel = await screen.findByRole('button', { name: /^Cancel request/ });
    await userEvent.click(cancel);
    expect(api.patch).toHaveBeenCalledWith('/time-off/1', { action: 'cancel' });
    expect(await screen.findByRole('status')).toHaveTextContent('Request canceled.');
    await userEvent.click(screen.getByRole('button', { name: /^Cancel request/ }));
    await waitFor(() => expect(screen.getByRole('alert')).toHaveTextContent('already approved'));
    within(screen.getByRole('list')).getAllByRole('listitem');
  });
});
