/** @author Yaseen (P3, Tier B)   UC-13 / FR-3.6, 3.6.1 / IR-1.11
 * GET /api/me/availability -> [{ id, weekday, startTime, endTime, preference }]  (times "HH:MM", weekday 1-7)
 * PUT /api/me/availability [{ weekday, startTime, endTime, preference }] replaces all; 422 END_NOT_AFTER_START { details.index }
 */
import { useEffect, useState } from 'react';
import { api } from '../api/client.js';
import useAsync from '../hooks/useAsync.js';
import ErrorBanner, { Loading, OkBanner } from '../components/ErrorBanner.jsx';
import { WEEKDAYS } from '../lib/format.js';

const load = () => api.get('/me/availability');
const blank = () => ({ weekday: 1, startTime: '09:00', endTime: '17:00', preference: 'available' });

export default function Availability() {
  const { data, error, loading } = useAsync(load);
  const [rows, setRows] = useState([]);
  const [saveErr, setSaveErr] = useState(null);
  const [ok, setOk] = useState('');
  useEffect(() => { if (data) setRows(data.map(({ weekday, startTime, endTime, preference }) => ({ weekday, startTime, endTime, preference }))); }, [data]);

  const set = (i, patch) => setRows((r) => r.map((x, j) => (j === i ? { ...x, ...patch } : x)));
  const save = async () => {
    setSaveErr(null); setOk('');
    try { setRows(await api.put('/me/availability', rows)); setOk('Availability saved.'); }
    catch (e) { setSaveErr(e); }
  };
  const badRow = saveErr?.details?.index;

  if (loading) return <Loading />;
  return (
    <section>
      <h1>Availability</h1>
      <ErrorBanner error={error} />
      {saveErr && badRow != null && <p className="note err">Row {badRow + 1}: {saveErr.message}</p>}
      {saveErr && badRow == null && <ErrorBanner error={saveErr} />}
      <OkBanner text={ok} />
      <div className="card">
        {rows.length === 0 && <p className="empty">No windows yet. Add one below.</p>}
        {rows.map((r, i) => (
          <div className="availrow" key={i}>
            <select aria-label="Day" value={r.weekday} onChange={(e) => set(i, { weekday: Number(e.target.value) })}>
              {WEEKDAYS.map((d, k) => <option key={d} value={k + 1}>{d}</option>)}
            </select>
            <input aria-label="Start" type="time" value={r.startTime} onChange={(e) => set(i, { startTime: e.target.value })} />
            <input aria-label="End" type="time" value={r.endTime} onChange={(e) => set(i, { endTime: e.target.value })} />
            <select aria-label="Preference" value={r.preference} onChange={(e) => set(i, { preference: e.target.value })}>
              <option value="preferred">Preferred</option><option value="available">Available</option><option value="unavailable">Unavailable</option>
            </select>
            <button className="btn small ghost" onClick={() => setRows(rows.filter((_, j) => j !== i))}>Delete</button>
          </div>
        ))}
        <div className="row">
          <button className="btn ghost" onClick={() => setRows([...rows, blank()])}>Add window</button>
          <button className="btn" onClick={save}>Save</button>
        </div>
      </div>
    </section>
  );
}
