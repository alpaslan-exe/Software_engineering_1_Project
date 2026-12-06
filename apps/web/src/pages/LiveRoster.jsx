/** @author Daniel Skliarov (P1)
 * LiveRosterUI «boundary» (IR-1.7; UC-14 View Live Roster, UC-15 Force Clock-Out).
 *
 * Who is on the floor now, with three counts (FR-6.1, FR-6.2). Updates within
 * 2 s without a reload (NFR-2.2): every clock event is pushed on `floor:global`
 * and the page refetches. Supervisors can force a clock-out with a reason (FR-2.3).
 */
import { useCallback, useEffect, useState } from 'react';
import { api } from '../api/client.js';
import { useRoom } from '../api/realtime.js';
import { useAuth } from '../auth/AuthContext.jsx';
import useAsync from '../hooks/useAsync.js';
import Confirm from '../components/Confirm.jsx';
import DataTable from '../components/DataTable.jsx';
import ErrorBanner, { Loading, OkBanner } from '../components/ErrorBanner.jsx';
import { fmtTime } from '../lib/format.js';
import { formatDuration } from '../lib/kiosk.js';
import '../styles/p1.css';

const loadRoster = () => api.get('/roster');

/** Re-renders every 30 s so the "on floor" durations keep moving. */
function useMinuteTicker() {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(id);
  }, []);
  return now;
}

export default function LiveRoster() {
  const { user } = useAuth();
  const { data, error, loading, reload } = useAsync(loadRoster);
  const refresh = useCallback(() => { reload(); }, [reload]);
  useRoom('floor:global', refresh);
  useRoom('schedule', refresh);
  const now = useMinuteTicker();

  const [target, setTarget] = useState(null);
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState(null);
  const [ok, setOk] = useState('');
  const canForce = user?.role === 'supervisor';

  const openDialog = (row) => { setTarget(row); setReason(''); setActionError(null); setOk(''); };

  const forceClose = async () => {
    setBusy(true);
    setActionError(null);
    try {
      await api.post(`/shifts/${target.shiftId}/force-close`, { reason });
      setOk(`${target.firstName} ${target.lastName} was clocked out.`);
      setTarget(null);
      reload();
    } catch (e) {
      setActionError(e);
    } finally {
      setBusy(false);
    }
  };

  const columns = [
    { key: 'name', header: 'Worker', render: (r) => `${r.firstName} ${r.lastName}` },
    { key: 'stationName', header: 'Station' },
    { key: 'clockIn', header: 'Clocked in', render: (r) => fmtTime(r.clockIn) },
    {
      key: 'onFloor',
      header: 'On floor',
      render: (r) => formatDuration(Math.max(0, Math.floor((now - Date.parse(r.clockIn)) / 60_000))),
    },
    {
      key: 'flags',
      header: 'Flags',
      render: (r) => (
        <>
          {r.isLate && <span className="tag tag-late">late</span>}{' '}
          {r.isWalkIn && <span className="tag">walk-in</span>}
        </>
      ),
    },
    ...(canForce
      ? [{
          key: 'action',
          header: '',
          render: (r) => (
            <button
              className="btn small ghost"
              onClick={() => openDialog(r)}
              aria-label={`Force clock-out ${r.firstName} ${r.lastName}`}
            >
              Force clock-out
            </button>
          ),
        }]
      : []),
  ];

  const counts = data?.counts;
  return (
    <section>
      <h1>Live Roster</h1>
      <OkBanner text={ok} />
      <ErrorBanner error={error} />
      {loading && !data && <Loading />}
      {counts && (
        <div className="stats">
          <div className="stat"><b data-testid="count-on-floor">{counts.onFloor}</b><span>On the floor</span></div>
          <div className="stat"><b data-testid="count-open">{counts.openShiftsUnclaimed}</b><span>Open shifts unclaimed</span></div>
          <div className={`stat ${counts.missedToday > 0 ? 'stat-warn' : ''}`}>
            <b data-testid="count-missed">{counts.missedToday}</b><span>Missed today</span>
          </div>
        </div>
      )}
      {data && (
        <div className="card">
          <DataTable columns={columns} rows={data.onFloor} rowKey="shiftId" empty="Nobody is clocked in right now." />
        </div>
      )}
      <Confirm
        open={Boolean(target)}
        title={target ? `Force clock-out ${target.firstName} ${target.lastName}?` : ''}
        confirmLabel="Clock out now"
        busy={busy || !reason.trim()}
        onConfirm={forceClose}
        onCancel={() => setTarget(null)}
      >
        <p className="muted">Their shift ends now and is flagged as forced on the timesheet.</p>
        <label>
          Reason (required)
          <textarea value={reason} onChange={(e) => setReason(e.target.value)} rows={3} maxLength={500} />
        </label>
        <ErrorBanner error={actionError} />
      </Confirm>
    </section>
  );
}
