/** @author Alpaslan Arslan (P4) */
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import UserAdmin, { capError } from '../src/pages/UserAdmin.jsx';
import { api } from '../src/api/client.js';
import { apiError } from './p4-test-utils.js';

vi.mock('../src/api/client.js', () => ({ api: { get: vi.fn(), post: vi.fn(), patch: vi.fn() } }));

const accounts = [
  { id: 1, username: 'manager', role: 'manager', active: true, workerId: null },
  { id: 2, username: 'mchen', role: 'worker', active: true, workerId: 10 },
  { id: 3, username: 'epark', role: 'worker', active: true, workerId: null },
  { id: 4, username: 'sortiz', role: 'worker', active: false, workerId: 11 },
];
const workers = [
  { id: 10, firstName: 'Maya', lastName: 'Chen', email: 'maya@x.com', badgeId: 'B1042', active: true, hourCap: 40, accountId: 2 },
  { id: 11, firstName: 'Sam', lastName: 'Ortiz', email: 'sam@x.com', badgeId: 'B1031', active: true, hourCap: 32, accountId: 4 },
  { id: 12, firstName: 'Ethan', lastName: 'Park', email: 'ethan@x.com', badgeId: 'B1050', active: true, hourCap: null, accountId: null },
];

function mockLoad() {
  vi.mocked(api.get).mockImplementation((path) => Promise.resolve(path === '/accounts' ? accounts : workers));
}

describe('UserAdmin (IR-1.9, UC-22, UC-23)', () => {
  beforeEach(() => {
    vi.mocked(api.get).mockReset();
    vi.mocked(api.post).mockReset();
    vi.mocked(api.patch).mockReset();
    mockLoad();
  });

  it('shows account stats and the accounts table', async () => {
    render(<UserAdmin />);
    expect(await screen.findByText('Maya Chen', { selector: 'strong' })).toBeInTheDocument();
    expect(screen.getByText('3 workers · 0 supervisors · 1 managers')).toBeInTheDocument();
    expect(screen.getByText('Blocked from log-in').previousSibling).toHaveTextContent('1');
    expect(screen.getByRole('button', { name: 'Not linked · Link to a worker' })).toBeInTheDocument();
    expect(screen.getByText('Showing 4 of 4 accounts')).toBeInTheDocument();
  });

  it('filters by search, role and status', async () => {
    render(<UserAdmin />);
    await screen.findByText('Maya Chen', { selector: 'strong' });
    await userEvent.type(screen.getByLabelText('Search'), 'B1031');
    expect(screen.getByText('Showing 1 of 4 accounts')).toBeInTheDocument();
    await userEvent.clear(screen.getByLabelText('Search'));
    await userEvent.selectOptions(screen.getByLabelText('Role'), 'manager');
    expect(screen.getByText('Showing 1 of 4 accounts')).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText('Role'), 'all');
    await userEvent.selectOptions(screen.getByLabelText('Status'), 'inactive');
    expect(screen.getByText('Showing 1 of 4 accounts')).toBeInTheDocument();
  });

  it('creates an account and links it in one step (FR-1.5, FR-1.7)', async () => {
    vi.mocked(api.post).mockResolvedValue({ id: 5, username: 'eparker' });
    vi.mocked(api.patch).mockResolvedValue({});
    render(<UserAdmin />);
    await userEvent.click(await screen.findByRole('button', { name: 'Create account' }));
    const dialog = screen.getByRole('dialog', { name: 'Create account' });
    await userEvent.type(within(dialog).getByLabelText('Username'), 'eparker');
    await userEvent.type(within(dialog).getByLabelText('Initial password'), 'pass1234');
    await userEvent.selectOptions(within(dialog).getByLabelText('Role'), 'worker');
    // Only worker records without an account are offered.
    const link = within(dialog).getByLabelText('Link to worker record (optional)');
    expect(within(link).getAllByRole('option').map((o) => o.textContent)).toEqual([
      'Not linked',
      'Ethan Park (B1050)',
    ]);
    await userEvent.selectOptions(link, '12');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Create account' }));
    expect(api.post).toHaveBeenCalledWith('/accounts', { username: 'eparker', password: 'pass1234', role: 'worker' });
    expect(api.patch).toHaveBeenCalledWith('/accounts/5', { workerId: 12 });
    expect(await screen.findByRole('status')).toHaveTextContent('Account eparker created.');
  });

  it('shows USERNAME_TAKEN inside the dialog', async () => {
    vi.mocked(api.post).mockRejectedValue(apiError(409, 'USERNAME_TAKEN', 'That username is already taken.'));
    render(<UserAdmin />);
    await userEvent.click(await screen.findByRole('button', { name: 'Create account' }));
    const dialog = screen.getByRole('dialog');
    await userEvent.type(within(dialog).getByLabelText('Username'), 'manager');
    await userEvent.type(within(dialog).getByLabelText('Initial password'), 'pass1234');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Create account' }));
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('That username is already taken.');
  });

  it('adds a worker record and shows BADGE_TAKEN (FR-1.9, 1.9.1)', async () => {
    vi.mocked(api.post).mockRejectedValueOnce(
      apiError(409, 'BADGE_TAKEN', 'That badge ID belongs to another worker record.'),
    ).mockResolvedValueOnce({ id: 13 });
    render(<UserAdmin />);
    await userEvent.click(await screen.findByRole('button', { name: 'Add worker' }));
    const dialog = screen.getByRole('dialog', { name: 'Add worker' });
    await userEvent.type(within(dialog).getByLabelText('First name'), 'Ana');
    await userEvent.type(within(dialog).getByLabelText('Last name'), 'Lopez');
    await userEvent.type(within(dialog).getByLabelText('Email'), 'ana@x.com');
    await userEvent.type(within(dialog).getByLabelText('Badge ID'), 'B1042');
    await userEvent.type(within(dialog).getByLabelText('Weekly hour cap'), '32');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Add worker' }));
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('That badge ID belongs to another worker record.');
    await userEvent.clear(within(dialog).getByLabelText('Badge ID'));
    await userEvent.type(within(dialog).getByLabelText('Badge ID'), 'B1060');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Add worker' }));
    expect(api.post).toHaveBeenLastCalledWith('/workers', {
      firstName: 'Ana', lastName: 'Lopez', email: 'ana@x.com', badgeId: 'B1060', hourCap: 32,
    });
    expect(await screen.findByRole('status')).toHaveTextContent('Added Ana Lopez.');
  });

  it('edits an hour cap in place and rejects a cap that is not positive (UC-23)', async () => {
    vi.mocked(api.patch).mockResolvedValue({});
    render(<UserAdmin />);
    await userEvent.click(await screen.findByRole('button', { name: 'Edit hour cap for Maya Chen' }));
    const input = screen.getByLabelText('Hour cap for Maya Chen');
    await userEvent.clear(input);
    await userEvent.type(input, '0');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(screen.getByRole('alert')).toHaveTextContent('between 1 and 80');
    expect(api.patch).not.toHaveBeenCalled();
    await userEvent.clear(input);
    await userEvent.type(input, '36');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(api.patch).toHaveBeenCalledWith('/workers/10', { hourCap: 36 });
  });

  it('disables an account from the row menu (FR-1.6)', async () => {
    vi.mocked(api.patch).mockResolvedValue({});
    render(<UserAdmin />);
    await userEvent.click(await screen.findByRole('button', { name: 'Actions for mchen' }));
    await userEvent.click(screen.getByRole('menuitem', { name: 'Disable account' }));
    expect(api.patch).toHaveBeenCalledWith('/accounts/2', { active: false });
    expect(await screen.findByRole('status')).toHaveTextContent('mchen is disabled.');
  });

  it('links and unlinks an account (FR-1.7) and shows WORKER_ALREADY_LINKED', async () => {
    vi.mocked(api.patch)
      .mockRejectedValueOnce(apiError(409, 'WORKER_ALREADY_LINKED', 'That worker record is already linked to another account.'))
      .mockResolvedValue({});
    render(<UserAdmin />);
    await userEvent.click(await screen.findByRole('button', { name: 'Not linked · Link to a worker' }));
    const dialog = screen.getByRole('dialog', { name: 'Link epark to a worker' });
    await userEvent.selectOptions(within(dialog).getByLabelText('Worker record'), '12');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Save link' }));
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('already linked');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Save link' }));
    expect(api.patch).toHaveBeenLastCalledWith('/accounts/3', { workerId: 12 });
    expect(await screen.findByRole('status')).toHaveTextContent('epark is linked to Ethan Park.');
  });

  it('marks a worker record inactive on the worker tab (FR-1.10)', async () => {
    vi.mocked(api.patch).mockResolvedValue({});
    render(<UserAdmin />);
    await userEvent.click(await screen.findByRole('tab', { name: 'Worker records' }));
    expect(screen.getByText('Showing 3 of 3 worker records')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Actions for Ethan Park' }));
    await userEvent.click(screen.getByRole('menuitem', { name: 'Mark inactive' }));
    expect(api.patch).toHaveBeenCalledWith('/workers/12', { active: false });
  });

  it('capError accepts 1..80 whole hours and blank', () => {
    expect(capError('')).toBe('');
    expect(capError('1')).toBe('');
    expect(capError('80')).toBe('');
    expect(capError('0')).not.toBe('');
    expect(capError('81')).not.toBe('');
    expect(capError('7.5')).not.toBe('');
  });
});
