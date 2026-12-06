/** @author Daniel Skliarov (P1)
 * TimesheetsUI «boundary» (IR-1.8; UC-21 View Timesheet, UC-20 Export Timesheets).
 *
 * Pick a worker and a date range to see each shift's clock-in, clock-out,
 * duration and flags with a total (FR-6.3). Managers can download the range
 * as CSV for payroll, with worker name and badge ID (FR-6.4, IR-3.2).
 */
import { useEffect, useState } from 'react';
import { api } from '../api/client.js';
import { useAuth } from '../auth/AuthContext.jsx';
import DataTable from '../components/DataTable.jsx';
import ErrorBanner, { Empty, Loading } from '../components/ErrorBanner.jsx';
import { fmtTime } from '../lib/format.js';
import { formatDuration } from '../lib/kiosk.js';
import '../styles/p1.css';

/** YYYY-MM-DD of a local Date. */
const isoDate = (d) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** Monday and Sunday of the current week (A6: weeks run Monday–Sunday). */
export function currentWeek(today = new Date()) {
  const monday = new Date(today);
  monday.setDate(today.getDate() - ((today.getDay() + 6) % 7));
  const sunday = new Date(monday);
  sunday.setDate(monday.getDate() + 6);
  return { from: isoDate(monday), to: isoDate(sunday) };
}

const FLAG_LABELS = { late: 'late', early: 'early', walk_in: 'walk-in', auto_closed: 'auto-closed', forced: 'forced' };

export default function Timesheets() {
  const { user } = useAuth();
  const isManager = user?.role === 'manager';
  const [workers, setWorkers] = useState([]);
  const [workerId, setWorkerId] = useState('');
  const [range, setRange] = useState(currentWeek);
  const [sheet, setSheet] = useState(null);
  const [error, setError] = useState(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    api.get('/workers').then(setWorkers).catch(setError);
  }, []);

  useEffect(() => {
    if (!workerId) { setSheet(null); return undefined; }
    if (range.to < range.from) {
      setSheet(null);
      setError({ message: 'The end date is before the start date.' });
      return undefined;
    }
    let live = true;
    setLoading(true);
    setError(null);
    api.get(`/timesheets?workerId=${workerId}&from=${range.from}&to=${range.to}`)
      .then((s) => { if (live) setSheet(s); })
      .catch((e) => { if (live) { setSheet(null); setError(e); } })
      .finally(() => { if (live) setLoading(false); });
    return () => { live = false; };
  }, [workerId, range]);

  const exportHref = `/api/timesheets/export.csv?from=${range.from}&to=${range.to}${workerId ? `&workerIds=${workerId}` : ''}`;

  const columns = [
    { key: 'date', header: 'Date' },
    { key: 'stationName', header: 'Station' },
    { key: 'clockIn', header: 'In', render: (r) => fmtTime(r.clockIn) },
    { key: 'clockOut', header: 'Out', render: (r) => (r.clockOut ? fmtTime(r.clockOut) : 'on floor') },
    { key: 'duration', header: 'Duration', render: (r) => (r.durationMinutes == null ? '—' : formatDuration(r.durationMinutes)) },
    {
      key: 'flags',
      header: 'Flags',
      render: (r) => r.flags.map((f) => <span key={f} className={`tag tag-${f}`}>{FLAG_LABELS[f] || f}</span>),
    },
  ];

  return (
    <section>
      <h1>Timesheets</h1>
      <div className="card row timesheet-filters">
        <label>
          Worker
          <select value={workerId} onChange={(e) => setWorkerId(e.target.value)}>
            <option value="">Choose a worker…</option>
            {workers.map((w) => (
              <option key={w.id} value={w.id}>{w.lastName}, {w.firstName} ({w.badgeId})</option>
            ))}
          </select>
        </label>
        <label>
          From
          <input type="date" value={range.from} onChange={(e) => setRange((r) => ({ ...r, from: e.target.value }))} />
        </label>
        <label>
          To
          <input type="date" value={range.to} onChange={(e) => setRange((r) => ({ ...r, to: e.target.value }))} />
        </label>
        {isManager && (
          <a className="btn ghost" href={exportHref} download>
            {workerId ? 'Export CSV (this worker)' : 'Export CSV (all workers)'}
          </a>
        )}
      </div>
      <ErrorBanner error={error} />
      {!workerId && <Empty>Choose a worker to see their timesheet.</Empty>}
      {loading && !sheet && <Loading />}
      {sheet && (
        <div className="card">
          <h2>
            {sheet.worker.firstName} {sheet.worker.lastName}
            <span className="muted">Badge {sheet.worker.badgeId} · Total {formatDuration(sheet.totalMinutes)}</span>
          </h2>
          <DataTable columns={columns} rows={sheet.shifts} empty="No shifts in this range." />
        </div>
      )}
    </section>
  );
}
