/** @author Yaseen (P3)   UC-07 / FR-3.2, 3.3, 3.3.1, 3.3.2 / IR-1.3
 * GET /api/schedule/open-shifts -> [{ id, date, startsAt, endsAt, stationName }]
 * POST /api/schedule/open-shifts/:id/claim -> 200 { shift } | 409 ALREADY_CLAIMED / OVERLAP / OVER_HOUR_CAP
 */
import { useState } from 'react';
import { api } from '../api/client.js';
import { useRoom } from '../api/realtime.js';
import useAsync from '../hooks/useAsync.js';
import ErrorBanner, { Empty, Loading, OkBanner } from '../components/ErrorBanner.jsx';
import ShiftCard from '../components/ShiftCard.jsx';

const loadOpen = () => api.get('/schedule/open-shifts');

export default function OpenShifts() {
  const { data, error, loading, reload } = useAsync(loadOpen);
  useRoom('schedule', () => reload());
  const [claimErr, setClaimErr] = useState(null);
  const [ok, setOk] = useState('');
  const [busy, setBusy] = useState(null);

  const claim = async (s) => {
    setClaimErr(null); setOk(''); setBusy(s.id);
    try {
      await api.post(`/schedule/open-shifts/${s.id}/claim`);
      setOk('Shift claimed. It is now on your schedule.');
    } catch (e) {
      setClaimErr(e); // server message names the conflicting shift (OVERLAP) or the cap (OVER_HOUR_CAP)
    } finally {
      setBusy(null);
      reload();
    }
  };

  return (
    <section>
      <h1>Open Shifts</h1>
      <OkBanner text={ok} />
      <ErrorBanner error={claimErr} />
      <ErrorBanner error={error} />
      {loading && !data && <Loading />}
      {data && data.length === 0 && <Empty>No open shifts right now. Check back after the next schedule is published.</Empty>}
      <ul className="list card">{(data || []).map((s) => (
        <li key={s.id}><ShiftCard shift={s} />
          <button className="btn small" disabled={busy === s.id} onClick={() => claim(s)}>Claim</button>
        </li>
      ))}</ul>
    </section>
  );
}
