/** @author Yaseen (P3)   UC-08 (cancel), UC-09 / FR-4.2, 4.4, 4.5 / IR-1.4
 * GET /api/swaps -> { outgoing: [swap], incoming: [swap] }
 * swap = { id, state, offered, wanted, requester, counterpart, createdAt, denyReason }
 *   offered/wanted = { id, startsAt, endsAt, stationName };  requester/counterpart = { workerId, name }
 * PATCH /api/swaps/:id { action: 'accept' | 'decline' | 'cancel' }
 */
import { useState } from 'react';
import { api } from '../api/client.js';
import { useRoom } from '../api/realtime.js';
import { useAuth } from '../auth/AuthContext.jsx';
import useAsync from '../hooks/useAsync.js';
import ErrorBanner, { Empty, Loading } from '../components/ErrorBanner.jsx';
import ShiftCard, { StateTag } from '../components/ShiftCard.jsx';
import { swapActions } from '../lib/swaps.js';

const loadSwaps = () => api.get('/swaps');
const label = (a) => a[0].toUpperCase() + a.slice(1);

function SwapRow({ swap, side, onAct, busy }) {
  return (
    <li className="swaprow">
      <div>
        <div className="muted">{side === 'incoming' ? `${swap.requester.name} offers` : 'You offer'}</div>
        <ShiftCard shift={swap.offered} />
        <div className="muted">{side === 'incoming' ? 'for your shift' : `for ${swap.counterpart.name}'s shift`}</div>
        <ShiftCard shift={swap.wanted} />
        {swap.denyReason && <div className="muted">Reason: {swap.denyReason}</div>}
      </div>
      <div className="swapside">
        <StateTag state={swap.state} />
        {swapActions(side, swap.state).map((a) => (
          <button key={a} disabled={busy} className={`btn small ${a === 'accept' ? '' : 'ghost'}`} onClick={() => onAct(swap, a)}>{label(a)}</button>
        ))}
      </div>
    </li>
  );
}

export default function SwapInbox() {
  const { user } = useAuth();
  const { data, error, loading, reload } = useAsync(loadSwaps);
  useRoom(`user:${user.id}`, (event) => {
    if (event?.type === 'swap.updated') reload();
  });
  const [actErr, setActErr] = useState(null);
  const [busy, setBusy] = useState(false);

  const act = async (swap, action) => {
    setActErr(null); setBusy(true);
    try { await api.patch(`/swaps/${swap.id}`, { action }); }
    catch (e) { setActErr(e); }
    finally { setBusy(false); reload(); }
  };

  return (
    <section>
      <h1>Swap Inbox</h1>
      <ErrorBanner error={error} />
      <ErrorBanner error={actErr} />
      {loading && !data && <Loading />}
      {data && (
        <>
          <h2>Incoming</h2>
          {data.incoming.length === 0 ? <Empty>No incoming requests.</Empty> :
            <ul className="list card">{data.incoming.map((s) => <SwapRow key={s.id} swap={s} side="incoming" onAct={act} busy={busy} />)}</ul>}
          <h2>Outgoing</h2>
          {data.outgoing.length === 0 ? <Empty>You have not requested any swaps. Open My Schedule and choose Request swap.</Empty> :
            <ul className="list card">{data.outgoing.map((s) => <SwapRow key={s.id} swap={s} side="outgoing" onAct={act} busy={busy} />)}</ul>}
        </>
      )}
    </section>
  );
}
