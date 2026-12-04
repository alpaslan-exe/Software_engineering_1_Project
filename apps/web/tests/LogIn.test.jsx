/** @author Alpaslan Arslan (P4) */
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import LogIn from '../src/pages/LogIn.jsx';
import { apiError } from './p4-test-utils.js';

// A plain stub, not vi.fn(): Vitest 2.1's spy result tracking re-raises a
// rejection the component already caught, which fails the test.
const auth = vi.hoisted(() => ({ calls: [], result: async () => ({}) }));
vi.mock('../src/auth/AuthContext.jsx', () => ({
  useAuth: () => ({
    login: (...args) => {
      auth.calls.push(args);
      return auth.result(...args);
    },
  }),
}));

function renderAt() {
  render(
    <MemoryRouter initialEntries={['/login']}>
      <Routes>
        <Route path="/login" element={<LogIn />} />
        <Route path="/" element={<p>Home screen</p>} />
      </Routes>
    </MemoryRouter>,
  );
}

describe('LogIn (IR-1.10, UC-01)', () => {
  beforeEach(() => {
    auth.calls = [];
    auth.result = async () => ({ id: 1, role: 'worker' });
  });

  it('logs in and goes to the home screen (FR-1.1.1)', async () => {
    renderAt();
    await userEvent.type(screen.getByLabelText('Username'), ' worker1 ');
    await userEvent.type(screen.getByLabelText('Password'), 'worker1');
    await userEvent.click(screen.getByRole('button', { name: 'Log In' }));
    expect(auth.calls).toEqual([['worker1', 'worker1']]);
    expect(await screen.findByText('Home screen')).toBeInTheDocument();
  });

  it('shows "Invalid username or password" and clears the password (FR-1.1.2)', async () => {
    auth.result = async () => {
      throw apiError(401, 'INVALID_CREDENTIALS', 'Invalid username or password');
    };
    renderAt();
    await userEvent.type(screen.getByLabelText('Username'), 'worker1');
    await userEvent.type(screen.getByLabelText('Password'), 'wrong');
    await userEvent.click(screen.getByRole('button', { name: 'Log In' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Invalid username or password');
    expect(screen.getByLabelText('Password')).toHaveValue('');
    expect(screen.queryByText('Home screen')).not.toBeInTheDocument();
  });

  it('keeps Log In disabled until both fields are filled', async () => {
    renderAt();
    const button = screen.getByRole('button', { name: 'Log In' });
    expect(button).toBeDisabled();
    await userEvent.type(screen.getByLabelText('Username'), 'a');
    expect(button).toBeDisabled();
    await userEvent.type(screen.getByLabelText('Password'), 'b');
    expect(button).toBeEnabled();
  });
});
