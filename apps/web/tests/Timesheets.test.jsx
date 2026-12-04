/** @author Daniel Skliarov (P1) */
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Timesheets, { currentWeek } from '../src/pages/Timesheets.jsx';
import { api } from '../src/api/client.js';
import { useAuth } from '../src/auth/AuthContext.jsx';

vi.mock('../src/api/client.js', () => ({ api: { get: vi.fn() } }));
vi.mock('../src/auth/AuthContext.jsx', () => ({ useAuth: vi.fn() }));

const workers = [{ id: 1, firstName: 'Ana', lastName: 'Lopez', badgeId: 'B1001' }];
const sheet = {
  worker: { id: 1, firstName: 'Ana', lastName: 'Lopez', badgeId: 'B1001' },
  shifts: [{
    id: 9, date: '2026-12-07', stationName: 'Packing',
    clockIn: '2026-12-07T14:06:00Z', clockOut: '2026-12-07T21:54:00Z', durationMinutes: 468, flags: ['late'],
  }],
  totalMinutes: 468,
};

describe('Timesheets (IR-1.8, UC-20, UC-21)', () => {
  beforeEach(() => {
    vi.mocked(api.get).mockReset().mockImplementation((path) =>
      Promise.resolve(path === '/workers' ? workers : sheet));
    vi.mocked(useAuth).mockReturnValue({ user: { id: 2, role: 'manager' } });
  });

  it('defaults to the current Monday-to-Sunday week', () => {
    expect(currentWeek(new Date(2026, 11, 9))).toEqual({ from: '2026-12-07', to: '2026-12-13' });
    expect(currentWeek(new Date(2026, 11, 13))).toEqual({ from: '2026-12-07', to: '2026-12-13' });
  });

  it("shows a worker's shifts with duration, flags and total (FR-6.3)", async () => {
    render(<Timesheets />);
    await userEvent.selectOptions(await screen.findByLabelText('Worker'), '1');
    expect(await screen.findByText('Ana Lopez')).toBeInTheDocument();
    expect(screen.getByText('Packing')).toBeInTheDocument();
    expect(screen.getAllByText('7 h 48 min').length).toBeGreaterThan(0);
    expect(screen.getByText('late')).toBeInTheDocument();
    expect(vi.mocked(api.get).mock.calls.some(([p]) => p.startsWith('/timesheets?workerId=1&from='))).toBe(true);
  });

  it('offers the CSV export to managers (FR-6.4)', async () => {
    render(<Timesheets />);
    const link = await screen.findByRole('link', { name: 'Export CSV (all workers)' });
    expect(link.getAttribute('href')).toMatch(/^\/api\/timesheets\/export\.csv\?from=\d{4}-\d\d-\d\d&to=\d{4}-\d\d-\d\d$/);
  });

  it('hides the export from supervisors', async () => {
    vi.mocked(useAuth).mockReturnValue({ user: { id: 3, role: 'supervisor' } });
    render(<Timesheets />);
    await screen.findByLabelText('Worker');
    expect(screen.queryByRole('link', { name: /Export CSV/ })).not.toBeInTheDocument();
  });
});
