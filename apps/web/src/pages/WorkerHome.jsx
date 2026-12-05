/** @author Yaseen (P3)   UC-06 / IR-1.13 / FR-1.12
 * GET /api/me/home -> { todayShifts, weekScheduledMinutes, hourCap, openShiftCount, next14Days,
 *   pending: { swapsIncoming: [swap], swapsOutgoing: [swap], timeOff: [{id,startDate,endDate,reason,state}] } }
 */
import { Link } from 'react-router-dom';
import { api } from '../api/client.js';
import { useRoom } from '../api/realtime.js';
import { useAuth } from '../auth/AuthContext.jsx';
import useAsync from '../hooks/useAsync.js';
import ErrorBanner, { Loading } from '../components/ErrorBanner.jsx';
import ShiftCard, { StateTag } from '../components/ShiftCard.jsx';
import { fmtDate, fmtHours, fmtTime } from '../lib/format.js';

const NOT_LINKED = 'Your account is not linked to a worker record yet. Ask your manager.';
const loadHome = () => api.get('/me/home');

function Linked({ user }) {
  const { data, error, loading, reload } = useAsync(loadHome);
  useRoom(`user:${user.id}`, (event) => {
    if (['swap.updated', 'schedule.changed', 'time_off.updated'].includes(event?.type)) reload();
  });
  if (loading) return <Loading />;
  if (error) return error.code === 'NOT_LINKED' ? <p className="note err">{NOT_LINKED}</p> : <ErrorBanner error={error} />;

  const { todayShifts, weekScheduledMinutes, hourCap, openShiftCount, next14Days, pending } = data;
  const swaps = [...pending.swapsOutgoing, ...pending.swapsIncoming];
  const requestCount = swaps.length + pending.timeOff.length;
  const left = hourCap != null ? Math.max(hourCap * 60 - weekScheduledMinutes, 0) : null;

  return (
    <>
      <h1>Hi, {user.worker?.firstName}</h1>
      <div className="banner">
        {todayShifts.length === 0 ? 'No shift today' : todayShifts.map((s) => (
          <div key={s.id}>Today · {fmtTime(s.startsAt)} – {fmtTime(s.endsAt)} <span className="muted">{s.stationName}</span></div>
        ))}
      </div>
      <div className="stats">
        <div className="stat"><b>{fmtHours(weekScheduledMinutes)}</b><span>Scheduled this week</span></div>
        <div className="stat"><b>{hourCap != null ? `${hourCap} h` : '—'}</b><span>Weekly hour cap{left != null && ` · ${fmtHours(left)} left`}</span></div>
        <div className="stat"><b>{openShiftCount}</b><span>Open shifts</span></div>
        <div className="stat"><b>{requestCount}</b><span>Pending requests</span></div>
      </div>
      <div className="two">
        <section className="card">
          <h2>My next 14 days <Link to="/schedule">View My Schedule</Link></h2>
          {next14Days.length === 0 ? <p className="empty">No upcoming shifts</p> : (
            <ul className="list">{next14Days.slice(0, 7).map((s) => (
              <li key={s.id}>{fmtDate(s.startsAt)} · {fmtTime(s.startsAt)} – {fmtTime(s.endsAt)} <span className="muted">{s.stationName}</span></li>
            ))}</ul>
          )}
        </section>
        <section className="card">
          <h2>Your requests</h2>
          {requestCount === 0 && <p className="empty">No pending requests</p>}
          <ul className="list">
            {swaps.map((s) => (
              <li key={`s${s.id}`}><span>Swap: <ShiftCard shift={s.offered} /></span><StateTag state={s.state} /></li>
            ))}
            {pending.timeOff.map((t) => (
              <li key={`t${t.id}`}><span>Time off: {t.startDate} → {t.endDate}</span><StateTag state={t.state} /></li>
            ))}
          </ul>
          <div className="row"><Link className="btn ghost" to="/time-off">Request time off</Link><Link className="btn ghost" to="/open-shifts">See open shifts</Link></div>
        </section>
      </div>
    </>
  );
}

export default function WorkerHome() {
  const { user } = useAuth();
  // FR-1.12: an unlinked worker account sees this message and no schedule functions.
  if (!user.workerId) return <p className="note err">{NOT_LINKED}</p>;
  return <Linked user={user} />;
}
