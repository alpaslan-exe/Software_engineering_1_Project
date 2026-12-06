/** @author Daniel Skliarov (P2) */
import { fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import ScheduleBuilder, { nextMonday, weekDays } from '../src/pages/ScheduleBuilder.jsx';
import { api } from '../src/api/client.js';
import { useRoom } from '../src/api/realtime.js';
import { apiError } from './p4-test-utils.js';

vi.mock('../src/api/client.js', () => ({ api: { get: vi.fn(), post: vi.fn(), patch: vi.fn() } }));
vi.mock('../src/api/realtime.js', () => ({ useRoom: vi.fn() }));

const templates = [{ id: 1, name: 'Standard week', effectiveFrom: '2026-01-01', effectiveTo: '2026-12-31', slotCount: 2 }];
const stations = [{ id: 3, code: 'PACK', name: 'Packing', zone: 'A' }];
const draft = (overrides = {}) => ({
  run: { id: 9, templateId: 1, weekStart: nextMonday(), state: 'draft', coveragePct: 50, unfilledCount: 1, ...overrides },
  shifts: [
    { id: 21, workerId: 5, stationId: 3, startsAt: `${nextMonday()}T14:00:00Z`, endsAt: `${nextMonday()}T18:00:00Z`, state: 'scheduled' },
    { id: 22, workerId: null, stationId: 3, startsAt: `${nextMonday()}T14:00:00Z`, endsAt: `${nextMonday()}T18:00:00Z`, state: 'open' },
  ],
  workers: [
    { id: 5, firstName: 'Ana', lastName: 'Lopez', scheduledMinutes: 240, hourCap: 40 },
    { id: 6, firstName: 'Bo', lastName: 'Carter', scheduledMinutes: 0, hourCap: 24 },
  ],
});

/** Routes GET calls; `runs` is what GET /schedule/runs returns. */
function mockGets(runs = []) {
  vi.mocked(api.get).mockImplementation((path) => {
    if (path === '/demand-templates') return Promise.resolve(templates);
    if (path === '/stations') return Promise.resolve(stations);
    if (path.startsWith('/schedule/runs?')) return Promise.resolve(runs);
    if (path === '/schedule/runs/9') return Promise.resolve(draft());
    return Promise.reject(new Error(`unexpected GET ${path}`));
  });
}

/** A dataTransfer stand-in for native drag-and-drop in jsdom. */
const dataTransfer = () => {
  const store = {};
  return { setData: (k, v) => { store[k] = v; }, getData: (k) => store[k] };
};

describe('ScheduleBuilder (IR-1.6, UC-17, UC-18, UC-19)', () => {
  beforeEach(() => {
    vi.mocked(api.get).mockReset();
    vi.mocked(api.post).mockReset();
    vi.mocked(api.patch).mockReset();
    vi.mocked(useRoom).mockReset();
  });

  it('starts on next Monday and lists 7 days', () => {
    expect(nextMonday(new Date(2026, 11, 6))).toBe('2026-12-07'); // a Sunday
    expect(nextMonday(new Date(2026, 11, 7))).toBe('2026-12-14'); // a Monday
    expect(weekDays('2026-12-07')).toEqual(['2026-12-07', '2026-12-08', '2026-12-09', '2026-12-10', '2026-12-11', '2026-12-12', '2026-12-13']);
  });

  it('generates a draft and shows coverage and the unfilled shifts (FR-5.3)', async () => {
    mockGets([]);
    vi.mocked(api.post).mockResolvedValue(draft());
    render(<ScheduleBuilder />);
    expect(await screen.findByText(/No schedule for this week yet/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Generate' }));
    expect(api.post).toHaveBeenCalledWith('/schedule/runs', { templateId: 1, weekStart: nextMonday() });
    expect(await screen.findByTestId('coverage')).toHaveTextContent('50%');
    expect(screen.getByTestId('unfilled')).toHaveTextContent('1');
    expect(screen.getByTestId('unfilled-list')).toHaveTextContent('PACK');
    expect(within(screen.getByTestId('row-5')).getByText('PACK')).toBeInTheDocument();
  });

  it('lists the workers missing inputs (FR-5.3.1)', async () => {
    mockGets([]);
    vi.mocked(api.post).mockRejectedValue(
      apiError(422, 'MISSING_INPUTS', 'Some active workers are missing availability or an hour cap.', {
        missing: [{ workerId: 7, name: 'Carl Test', missing: ['availability', 'hourCap'] }],
      }),
    );
    render(<ScheduleBuilder />);
    await userEvent.click(await screen.findByRole('button', { name: 'Generate' }));
    expect(await screen.findByLabelText('Missing inputs')).toHaveTextContent('Carl Test: missing availability and hour cap');
  });

  it('moves a shift when it is dropped on another worker (FR-5.4)', async () => {
    mockGets([{ id: 9, weekStart: nextMonday(), state: 'draft', coveragePct: 50, unfilledCount: 1 }]);
    vi.mocked(api.patch).mockResolvedValue(draft({ coveragePct: 100, unfilledCount: 0 }));
    render(<ScheduleBuilder />);
    const chip = await screen.findByTestId('shift-22');
    const dt = dataTransfer();
    fireEvent.dragStart(chip, { dataTransfer: dt });
    fireEvent.drop(screen.getByTestId('row-6'), { dataTransfer: dt });
    expect(api.patch).toHaveBeenCalledWith('/schedule/runs/9/shifts/22', { workerId: 6 });
    expect(await screen.findByTestId('coverage')).toHaveTextContent('100%');
  });

  it('shows the server message when a drop breaks a rule', async () => {
    mockGets([{ id: 9, weekStart: nextMonday(), state: 'draft', coveragePct: 50, unfilledCount: 1 }]);
    vi.mocked(api.patch).mockRejectedValue(apiError(409, 'OVER_HOUR_CAP', 'This shift would put Bo Carter over their weekly hour cap of 24 h.'));
    render(<ScheduleBuilder />);
    const dt = dataTransfer();
    fireEvent.dragStart(await screen.findByTestId('shift-21'), { dataTransfer: dt });
    fireEvent.drop(screen.getByTestId('row-6'), { dataTransfer: dt });
    expect(await screen.findByRole('alert')).toHaveTextContent('over their weekly hour cap');
  });

  it('publishes after a confirm (FR-5.5)', async () => {
    mockGets([{ id: 9, weekStart: nextMonday(), state: 'draft', coveragePct: 50, unfilledCount: 1 }]);
    vi.mocked(api.post).mockResolvedValue(draft({ state: 'published' }));
    render(<ScheduleBuilder />);
    await userEvent.click(await screen.findByRole('button', { name: 'Publish' }));
    const dialog = screen.getByRole('dialog');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Publish' }));
    expect(api.post).toHaveBeenCalledWith('/schedule/runs/9/publish', {});
    expect(await screen.findByRole('status')).toHaveTextContent('Schedule published');
    expect(screen.queryByRole('button', { name: 'Publish' })).not.toBeInTheDocument();
    expect(screen.getByTestId('shift-21')).toHaveAttribute('draggable', 'false');
  });

  it('reloads on schedule events', async () => {
    mockGets([]);
    render(<ScheduleBuilder />);
    await screen.findByText(/No schedule for this week yet/);
    const call = vi.mocked(useRoom).mock.calls.find(([room]) => room === 'schedule');
    expect(call).toBeTruthy();
  });
});
