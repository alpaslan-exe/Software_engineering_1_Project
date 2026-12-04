/** @author Alpaslan Arslan (P4) */
/**
 * LogInUI «boundary» (IR-1.10, UC-01, FR-1.1–1.2).
 * Username and password form. A wrong username or password, or a disabled
 * account, shows "Invalid username or password" (FR-1.1.2). On success the
 * app's index route sends the user to their role's home screen.
 */
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { useAuth } from '../auth/AuthContext.jsx';
import '../styles/p4.css';

export default function LogIn() {
  const { login } = useAuth();
  const navigate = useNavigate();
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  async function submit(event) {
    event.preventDefault();
    setError('');
    setBusy(true);
    try {
      await login(username.trim(), password);
      navigate('/', { replace: true });
    } catch (err) {
      setError(err?.message || 'Something went wrong.');
      setPassword('');
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="p4-login">
      <form className="p4-card p4-login__card" onSubmit={submit} noValidate>
        <div className="p4-login__brand">
          <span className="p4-login__logo" aria-hidden="true">S</span>
          <h1>ShiftDeck</h1>
        </div>
        <p className="p4-muted">Log in to see your schedule.</p>

        {error && (
          <p className="p4-error" role="alert">
            {error}
          </p>
        )}

        <label className="p4-field">
          <span>Username</span>
          <input
            name="username"
            autoComplete="username"
            autoCapitalize="none"
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            required
          />
        </label>
        <label className="p4-field">
          <span>Password</span>
          <input
            name="password"
            type="password"
            autoComplete="current-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            required
          />
        </label>
        <button className="p4-btn p4-btn--primary p4-btn--block" disabled={busy || !username || !password}>
          {busy ? 'Logging in…' : 'Log In'}
        </button>
      </form>
    </main>
  );
}
