/** @author Daniel Skliarov (P2)
 * ScheduleBuilderUI «boundary» (IR-1.6; UC-17 Generate, UC-18 Adjust, UC-19 Publish).
 *
 * The manager picks a template and a week, generates a draft (FR-5.3), sees
 * the coverage and the unfilled shifts in amber, drags shifts between workers
 * or to the Unfilled lane (FR-5.4), and publishes with a confirm (FR-5.5).
 * A published week is shown read-only. Changes by anyone arrive on the
 * `schedule` room and the page reloads the run.
 */
import { useCallback, useEffect, useMemo, useState } from 'react';
import { api } from '../api/client.js';
import { useRoom } from '../api/realtime.js';
import Confirm from '../components/Confirm.jsx';
import ErrorBanner, { Empty, Loading, OkBanner } from '../components/ErrorBanner.jsx';
import { fmtHours, fmtTime } from '../lib/format.js';
import '../styles/p2.css';

/** YYYY-MM-DD of a local Date. */
const isoDate = (d) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** The Monday after `today` (A6: weeks run Monday–Sunday). */
export function nextMonday(today = new Date()) {
  const d = new Date(today);
  d.setDate(d.getDate() + (((8 - d.getDay()) % 7) || 7));
  return isoDate(d);
}

/** The 7 dates of the week starting `weekStart` (YYYY-MM-DD). */
export function weekDays(weekStart) {
  const [y, m, day] = weekStart.split('-').map(Number);
  return Array.from({ length: 7 }, (_, i) => isoDate(new Date(y, m - 1, day + i)));
}

const dayLabel = (iso) => {
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' });
};

const UNFILLED = 'unfilled';

export default function ScheduleBuilder() {
  const [templates, setTemplates] = useState([]);
  const [stations, setStations] = useState({});
  const [templateId, setTemplateId] = useState('');
  const [weekStart, setWeekStart] = useState(nextMonday);
  const [view, setView] = useState(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(null);
  const [ok, setOk] = useState('');
  const [confirmOpen, setConfirmOpen] = useState(false);

  useEffect(() => {
    Promise.all([api.get('/demand-templates'), api.get('/stations')])
      .then(([ts, ss]) => {
        setTemplates(ts);
        if (ts.length) setTemplateId(String(ts[0].id));
        setStations(Object.fromEntries(ss.map((s) => [s.id, s])));
      })
      .catch(setError);
  }, []);

  /** Loads the week's draft, or its published run, or nothing. */
  const loadWeek = useCallback(async () => {
    setLoading(true);
    try {
      const runs = await api.get(`/schedule/runs?weekStart=${weekStart}`);
      const pick = runs.find((r) => r.state === 'draft') || runs.find((r) => r.state === 'published');
      setView(pick ? await api.get(`/schedule/runs/${pick.id}`) : null);
    } catch (e) {
      setError(e);
    } finally {
      setLoading(false);
    }
  }, [weekStart]);

  useEffect(() => { loadWeek(); }, [loadWeek]);
  useRoom('schedule', loadWeek);

  const run = view?.run;
  const isDraft = run?.state === 'draft';

  const act = async (fn, message) => {
    setBusy(true);
    setError(null);
    setOk('');
    try {
      setView(await fn());
      if (message) setOk(message);
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  };

  /** ScheduleBuilderUI.generate() */
  const generate = () =>
    act(
      () => api.post('/schedule/runs', { templateId: Number(templateId), weekStart }),
      'Draft generated. Drag shifts to adjust, then publish.',
    );

  /** ScheduleBuilderUI.moveShift(shiftId, workerId | null) */
  const moveShift = (shiftId, workerId) =>
    act(() => api.patch(`/schedule/runs/${run.id}/shifts/${shiftId}`, { workerId }));

  /** ScheduleBuilderUI.publish() */
  const publish = async () => {
    setConfirmOpen(false);
    await act(() => api.post(`/schedule/runs/${run.id}/publish`, {}), 'Schedule published. Workers with shifts were emailed.');
  };

  const days = useMemo(() => weekDays(weekStart), [weekStart]);
  const rows = useMemo(() => {
    if (!view) return [];
    const byRow = new Map();
    for (const s of view.shifts) {
      const key = s.workerId ?? UNFILLED;
      if (!byRow.has(key)) byRow.set(key, []);
      byRow.get(key).push(s);
    }
    const unfilled = { key: UNFILLED, label: 'Unfilled', sub: `${byRow.get(UNFILLED)?.length || 0} open`, shifts: byRow.get(UNFILLED) || [] };
    const workers = view.workers.map((w) => ({
      key: w.id,
      label: `${w.firstName} ${w.lastName}`,
      sub: `${fmtHours(w.scheduledMinutes)} / ${w.hourCap ?? '—'} h`,
      over: w.hourCap != null && w.scheduledMinutes > w.hourCap * 60,
      shifts: byRow.get(w.id) || [],
    }));
    return [unfilled, ...workers];
  }, [view]);

  const onDrop = (e, rowKey) => {
    e.preventDefault();
    const shiftId = Number(e.dataTransfer.getData('text/plain'));
    if (!shiftId || !isDraft || busy) return;
    const shift = view.shifts.find((s) => s.id === shiftId);
    const workerId = rowKey === UNFILLED ? null : rowKey;
    if (!shift || (shift.workerId ?? null) === workerId) return;
    moveShift(shiftId, workerId);
  };

  const unfilledShifts = view?.shifts.filter((s) => s.workerId == null) || [];
  const missing = error?.code === 'MISSING_INPUTS' ? error.details?.missing || [] : [];

  return (
    <section className="builder">
      <h1>Schedule Builder</h1>
      <div className="card row builder-controls">
        <label>
          Template
          <select value={templateId} onChange={(e) => setTemplateId(e.target.value)}>
            {templates.map((t) => (
              <option key={t.id} value={t.id}>{t.name} ({t.effectiveFrom} – {t.effectiveTo})</option>
            ))}
          </select>
        </label>
        <label>
          Week starting (Monday)
          <input type="date" value={weekStart} onChange={(e) => setWeekStart(e.target.value)} />
        </label>
        <button className="btn" onClick={generate} disabled={busy || !templateId || run?.state === 'published'}>
          {run?.state === 'draft' ? 'Regenerate' : 'Generate'}
        </button>
        {isDraft && (
          <button className="btn" onClick={() => setConfirmOpen(true)} disabled={busy}>Publish</button>
        )}
      </div>

      <OkBanner text={ok} />
      <ErrorBanner error={error} />
      {missing.length > 0 && (
        <ul className="note warn" aria-label="Missing inputs">
          {missing.map((m) => (
            <li key={m.workerId}>{m.name}: missing {m.missing.map((x) => (x === 'hourCap' ? 'hour cap' : x)).join(' and ')}</li>
          ))}
        </ul>
      )}
      {loading && !view && <Loading />}
      {!loading && !view && <Empty>No schedule for this week yet. Choose a template and press Generate.</Empty>}

      {view && (
        <>
          <div className="stats">
            <div className="stat"><b data-testid="coverage">{run.coveragePct}%</b><span>Coverage</span></div>
            <div className={`stat ${run.unfilledCount > 0 ? 'stat-warn' : ''}`}>
              <b data-testid="unfilled">{run.unfilledCount}</b><span>Unfilled shifts</span>
            </div>
            <div className="stat"><b>{isDraft ? 'Draft' : 'Published'}</b><span>Week of {dayLabel(weekStart)}</span></div>
          </div>
          {unfilledShifts.length > 0 && (
            <p className="note warn" data-testid="unfilled-list">
              Unfilled:{' '}
              {unfilledShifts.map((s) => `${stations[s.stationId]?.code ?? s.stationId} ${dayLabel(isoDate(new Date(s.startsAt)))} ${fmtTime(s.startsAt)}`).join(' · ')}
            </p>
          )}
          <div className="card builder-grid-wrap">
            <table className="builder-grid">
              <thead>
                <tr>
                  <th>Worker</th>
                  {days.map((d) => <th key={d}>{dayLabel(d)}</th>)}
                </tr>
              </thead>
              <tbody>
                {rows.map((row) => (
                  <tr
                    key={row.key}
                    className={row.key === UNFILLED ? 'lane-unfilled' : ''}
                    data-testid={`row-${row.key}`}
                    onDragOver={(e) => isDraft && e.preventDefault()}
                    onDrop={(e) => onDrop(e, row.key)}
                  >
                    <th scope="row">
                      {row.label}
                      <span className={`muted ${row.over ? 'over' : ''}`}>{row.sub}</span>
                    </th>
                    {days.map((d) => (
                      <td key={d}>
                        {row.shifts
                          .filter((s) => isoDate(new Date(s.startsAt)) === d)
                          .map((s) => (
                            <div
                              key={s.id}
                              className={`chip ${s.workerId == null ? 'chip-open' : ''}`}
                              draggable={isDraft}
                              data-testid={`shift-${s.id}`}
                              onDragStart={(e) => e.dataTransfer.setData('text/plain', String(s.id))}
                              title={isDraft ? 'Drag to another worker or to Unfilled' : undefined}
                            >
                              <b>{stations[s.stationId]?.code ?? s.stationId}</b> {fmtTime(s.startsAt)}–{fmtTime(s.endsAt)}
                            </div>
                          ))}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}

      <Confirm
        open={confirmOpen}
        title={`Publish the schedule for the week of ${dayLabel(weekStart)}?`}
        confirmLabel="Publish"
        busy={busy}
        onConfirm={publish}
        onCancel={() => setConfirmOpen(false)}
      >
        <p className="muted">
          Every worker with a shift gets an email. Unfilled shifts become open shifts workers can claim.
          A published schedule can no longer be changed here.
        </p>
      </Confirm>
    </section>
  );
}
