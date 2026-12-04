/** @author Alpaslan Arslan (P4) */
/**
 * Time-off half of SupervisorQueueUI «boundary» (IR-1.5, UC-12, FR-3.5,
 * 3.5.1). Lists pending requests with Approve and Deny. Approving reopens
 * the worker's overlapping shifts; the server emails the worker. Embedded in
 * P3's Supervisor Queue page; refreshes on `queue.changed` (kind time_off).
 */
import { useCallback, useEffect, useState } from 'react';
import { api } from '../api/client.js';
import { useRoom } from '../api/realtime.js';
import { formatDateRange } from './timeOffFormat.js';
import '../styles/p4.css';

export default function TimeOffApprovalPanel() {
  const [requests, setRequests] = useState([]);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [busyId, setBusyId] = useState(null);

  const load = useCallback(async () => {
    try {
      setRequests(await api.get('/time-off?state=pending'));
    } catch (err) {
      setError(err.message);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  useRoom('role:supervisor', (event) => {
    if (event?.type === 'queue.changed' && event?.data?.kind === 'time_off') load();
  });

  async function decide(request, action) {
    setError('');
    setNotice('');
    setBusyId(request.id);
    try {
      const res = await api.patch(`/time-off/${request.id}`, { action });
      const n = res.reopenedShiftIds?.length ?? 0;
      const who = request.workerName;
      setNotice(
        action === 'approve'
          ? `Approved ${who}'s time off.` +
              (n ? ` ${n} shift${n === 1 ? '' : 's'} reopened as open shift${n === 1 ? '' : 's'}.` : '')
          : `Denied ${who}'s time off.`,
      );
      await load();
    } catch (err) {
      setError(err.message);
      await load();
    } finally {
      setBusyId(null);
    }
  }

  return (
    <section className="p4-panel" aria-labelledby="time-off-panel-title">
      <h2 id="time-off-panel-title" className="p4-subhead">
        Time-off requests <span className="p4-count">{requests.length}</span>
      </h2>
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
      {requests.length === 0 ? (
        <p className="p4-muted">No pending time-off requests.</p>
      ) : (
        <ul className="p4-list">
          {requests.map((r) => (
            <li key={r.id} className="p4-card p4-list__item">
              <div>
                <strong>{r.workerName}</strong>
                <p>{formatDateRange(r.startDate, r.endDate)}</p>
                {r.reason && <p className="p4-muted">{r.reason}</p>}
              </div>
              <div className="p4-list__actions">
                <button
                  className="p4-btn"
                  disabled={busyId === r.id}
                  onClick={() => decide(r, 'deny')}
                  aria-label={`Deny ${r.workerName}`}
                >
                  Deny
                </button>
                <button
                  className="p4-btn p4-btn--primary"
                  disabled={busyId === r.id}
                  onClick={() => decide(r, 'approve')}
                  aria-label={`Approve ${r.workerName}`}
                >
                  Approve
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
