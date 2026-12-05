/** @author Yaseen (P3)   UC-06, UC-08 (request side) / FR-3.1, FR-4.1 / IR-1.2
 * GET /api/me/schedule -> [{ id, date, startsAt, endsAt, stationId, stationName, state }]
 * GET /api/swaps/candidates?offeredShiftId -> [{ shiftId, workerId, workerName, startsAt, endsAt, stationName }]
 * POST /api/swaps { offeredShiftId, wantedShiftId }
 */
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { api } from '../api/client.js';
import { useRoom } from '../api/realtime.js';
import { useAuth } from '../auth/AuthContext.jsx';
import useAsync from '../hooks/useAsync.js';
import ErrorBanner, { Empty, Loading } from '../components/ErrorBanner.jsx';
import ShiftCard from '../components/ShiftCard.jsx';

const loadSchedule = () => api.get('/me/schedule');

function SwapPicker({ offered, onClose }) {
  const nav = useNavigate();
  const [load] = useState(() => () => api.get(`/swaps/candidates?offeredShiftId=${offered.id}`));
  const { data, error, loading } = useAsync(load);
  const [sendErr, setSendErr] = useState(null);
  const send = async (c) => {
    setSendErr(null);
    try { await api.post('/swaps', { offeredShiftId: offered.id, wantedShiftId: c.shiftId }); nav('/swaps'); }
    catch (e) { setSendErr(e); } // NOT_SHIFT_HOLDER / SHIFT_NOT_SWAPPABLE: server message explains
  };
  return (
    <div className="modal" role="dialog" aria-modal="true" aria-label="Request swap">
      <div className="modal-box">
        <h2>Swap this shift</h2>
        <p><ShiftCard shift={offered} /></p>
        <h3>Pick the coworker shift you want</h3>
        {loading && <Loading />}
        <ErrorBanner error={error} />
        {data && data.length === 0 && <Empty>No coworker shifts can be requested right now.</Empty>}
        <ul className="list">{(data || []).map((c) => (
          <li key={c.shiftId}><ShiftCard shift={{ ...c, workerName: c.workerName }} />
            <button className="btn small" onClick={() => send(c)}>Request swap</button></li>
        ))}</ul>
        <ErrorBanner error={sendErr} />
        <button className="btn ghost" onClick={onClose}>Close</button>
      </div>
    </div>
  );
}

export default function MySchedule() {
  const { user } = useAuth();
  const { data, error, loading, reload } = useAsync(loadSchedule);
  useRoom(`user:${user.id}`, (event) => {
    if (event?.type === 'schedule.changed') reload();
  });
  const [swapping, setSwapping] = useState(null);
  if (loading) return <Loading />;
  return (
    <section>
      <h1>My Schedule</h1>
      <ErrorBanner error={error} />
      {data && data.length === 0 && <Empty>No upcoming shifts</Empty>}
      <ul className="list card">{(data || []).map((s) => (
        <li key={s.id}><ShiftCard shift={s} />
          {s.state === 'scheduled' && new Date(s.startsAt) > new Date() && (
            <button className="btn small ghost" onClick={() => setSwapping(s)}>Request swap</button>
          )}
        </li>
      ))}</ul>
      {swapping && <SwapPicker offered={swapping} onClose={() => setSwapping(null)} />}
    </section>
  );
}
