/** @author Alpaslan Arslan (P4) */
/**
 * TimeOffUI «boundary» (IR-1.12, UC-11, FR-3.4, 3.4.1, 3.8).
 * Request form (start date, end date, reason) and the worker's own requests
 * with their status; a pending request can be canceled. Refreshes when the
 * server pushes `time_off.updated` to the worker's `user:<id>` room.
 */
import { useCallback, useEffect, useState } from 'react';
import { api } from '../api/client.js';
import { useRoom } from '../api/realtime.js';
import { useAuth } from '../auth/AuthContext.jsx';
import { formatDateRange } from '../components/timeOffFormat.js';
import '../styles/p4.css';

const EMPTY = { startDate: '', endDate: '', reason: '' };

export default function TimeOff() {
  const { user } = useAuth();
  const [requests, setRequests] = useState([]);
  const [form, setForm] = useState(EMPTY);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      setRequests(await api.get('/time-off'));
    } catch (err) {
      setError(err.message);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  useRoom(user ? `user:${user.id}` : null, (event) => {
    if (event?.type === 'time_off.updated') load();
  });

  function set(field) {
    return (e) => setForm((f) => ({ ...f, [field]: e.target.value }));
  }

  async function submit(event) {
    event.preventDefault();
    setError('');
    setNotice('');
    if (!form.startDate || !form.endDate) {
      setError('Enter a start date and an end date.');
      return;
    }
    // FR-3.4.1, checked here for speed; the server checks it too.
    if (form.endDate < form.startDate) {
      setError('The end date is before the start date.');
      return;
    }
    setBusy(true);
    try {
      await api.post('/time-off', form);
      setForm(EMPTY);
      setNotice('Request sent. A supervisor will review it.');
      await load();
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  async function cancel(request) {
    setError('');
    setNotice('');
    try {
      await api.patch(`/time-off/${request.id}`, { action: 'cancel' });
      setNotice('Request canceled.');
      await load();
    } catch (err) {
      setError(err.message);
    }
  }

  return (
    <section className="p4-page">
      <header className="p4-page__head">
        <p className="p4-eyebrow">Time off</p>
        <h1>Request time off</h1>
      </header>

      {error && (
        <p className="p4-error" role="alert">
          {error}
        </p>
      )}
      {notice && (
        <p className="p4-notice" role="status">
          {notice}
        </p>
      )}

      <form className="p4-card p4-form" onSubmit={submit} noValidate>
        <div className="p4-form__row">
          <label className="p4-field">
            <span>Start date</span>
            <input type="date" name="startDate" value={form.startDate} onChange={set('startDate')} />
          </label>
          <label className="p4-field">
            <span>End date</span>
            <input type="date" name="endDate" value={form.endDate} onChange={set('endDate')} />
          </label>
        </div>
        <label className="p4-field">
          <span>Reason</span>
          <textarea name="reason" rows={2} maxLength={500} value={form.reason} onChange={set('reason')} />
        </label>
        <button className="p4-btn p4-btn--primary" disabled={busy}>
          {busy ? 'Sending…' : 'Submit request'}
        </button>
      </form>

      <h2 className="p4-subhead">My requests</h2>
      {requests.length === 0 ? (
        <p className="p4-muted">You have no time-off requests.</p>
      ) : (
        <ul className="p4-list">
          {requests.map((r) => (
            <li key={r.id} className="p4-card p4-list__item">
              <div>
                <strong>{formatDateRange(r.startDate, r.endDate)}</strong>
                {r.reason && <p className="p4-muted">{r.reason}</p>}
              </div>
              <div className="p4-list__actions">
                <span className={`p4-pill p4-pill--${r.state}`}>{r.state}</span>
                {r.state === 'pending' && (
                  <button className="p4-btn" onClick={() => cancel(r)} aria-label={`Cancel request ${formatDateRange(r.startDate, r.endDate)}`}>
                    Cancel
                  </button>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
