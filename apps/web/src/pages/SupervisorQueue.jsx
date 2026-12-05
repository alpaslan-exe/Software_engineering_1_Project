/** @author Yaseen (P3, swap panel). The time-off panel (components/TimeOffApprovalPanel.jsx) belongs to Alp (P4).
 * UC-10 / FR-4.3, 4.3.1-4.3.3 / IR-1.5
 * GET /api/swaps?state=accepted -> [swap];  PATCH /api/swaps/:id { action: 'approve' | 'deny' }
 * An approve that breaks the cap/overlap rule comes back 200 with state "denied" + denyReason (FR-4.3.1).
 */
import { useState } from 'react';
import { api } from '../api/client.js';
import { useRoom } from '../api/realtime.js';
import TimeOffApprovalPanel from '../components/TimeOffApprovalPanel.jsx';
import useAsync from '../hooks/useAsync.js';
import ErrorBanner, { Empty, Loading, OkBanner } from '../components/ErrorBanner.jsx';
import ShiftCard from '../components/ShiftCard.jsx';

const loadQueue = () => api.get('/swaps?state=accepted');

function SwapPanel() {
  const { data, error, loading, reload } = useAsync(loadQueue);
  useRoom('role:supervisor', (event) => {
    if (event?.type === 'queue.changed') reload();
  });
  const [actErr, setActErr] = useState(null);
  const [result, setResult] = useState('');
  const [busy, setBusy] = useState(false);

  const decide = async (swap, action) => {
    setActErr(null); setResult(''); setBusy(true);
    try {
      const res = await api.patch(`/swaps/${swap.id}`, { action });
      if (res.state === 'approved') setResult('Swap approved. Both shifts were reassigned.');
      else if (res.state === 'denied') setResult(`Swap denied${res.denyReason ? `: ${res.denyReason}` : '.'}`);
      else if (res.state === 'stale') setResult('That swap is out of date because a shift changed. It was closed.');
    } catch (e) { setActErr(e); }
    finally { setBusy(false); reload(); }
  };

  return (
    <section className="card">
      <h2>Swap requests</h2>
      <ErrorBanner error={error} />
      <ErrorBanner error={actErr} />
      <OkBanner text={result} />
      {loading && !data && <Loading />}
      {data && data.length === 0 && <Empty>No swaps waiting for approval.</Empty>}
      <ul className="list">{(data || []).map((s) => (
        <li key={s.id} className="swaprow">
          <div>
            <div className="muted">{s.requester.name} gives</div><ShiftCard shift={s.offered} />
            <div className="muted">{s.counterpart.name} gives</div><ShiftCard shift={s.wanted} />
          </div>
          <div className="swapside">
            <button className="btn small" disabled={busy} onClick={() => decide(s, 'approve')}>Approve</button>
            <button className="btn small ghost" disabled={busy} onClick={() => decide(s, 'deny')}>Deny</button>
          </div>
        </li>
      ))}</ul>
    </section>
  );
}

export default function SupervisorQueue() {
  return (
    <section>
      <h1>Supervisor Queue</h1>
      <SwapPanel />
      <TimeOffApprovalPanel />
    </section>
  );
}
