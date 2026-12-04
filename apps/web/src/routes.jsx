/** @author Yaseen (P3) */
// SHARED FILE: other owners add ONE line to ROUTES for their page, nothing else.
import { Navigate, Route, Routes } from 'react-router-dom';
import Layout from './components/Layout.jsx';
import RequireRole from './auth/RequireRole.jsx';
import { useAuth } from './auth/AuthContext.jsx';
import { homePathFor } from './lib/roles.js';

import LogIn from './pages/LogIn.jsx';
import NotAuthorized from './pages/NotAuthorized.jsx';
import ClockKiosk from './pages/ClockKiosk.jsx';
import WorkerHome from './pages/WorkerHome.jsx';
import MySchedule from './pages/MySchedule.jsx';
import OpenShifts from './pages/OpenShifts.jsx';
import SwapInbox from './pages/SwapInbox.jsx';
import TimeOff from './pages/TimeOff.jsx';
import Availability from './pages/Availability.jsx';
import SupervisorQueue from './pages/SupervisorQueue.jsx';
import ScheduleBuilder from './pages/ScheduleBuilder.jsx';
import LiveRoster from './pages/LiveRoster.jsx';
import Timesheets from './pages/Timesheets.jsx';
import UserAdmin from './pages/UserAdmin.jsx';

const W = ['worker'];
const S = ['supervisor'];
const M = ['manager'];
const SM = ['supervisor', 'manager'];

// path, element, roles allowed
export const ROUTES = [
  { path: '/home', element: <WorkerHome />, roles: W },
  { path: '/schedule', element: <MySchedule />, roles: W },
  { path: '/open-shifts', element: <OpenShifts />, roles: W },
  { path: '/swaps', element: <SwapInbox />, roles: W },
  { path: '/time-off', element: <TimeOff />, roles: W },
  { path: '/availability', element: <Availability />, roles: W },
  { path: '/queue', element: <SupervisorQueue />, roles: S },
  { path: '/builder', element: <ScheduleBuilder />, roles: M },
  { path: '/roster', element: <LiveRoster />, roles: SM },
  { path: '/timesheets', element: <Timesheets />, roles: SM },
  { path: '/admin', element: <UserAdmin />, roles: M },
];

function RootRedirect() {
  const { user, loading } = useAuth();
  if (loading) return <p className="center-note">Loading…</p>;
  return <Navigate to={user ? homePathFor(user.role) : '/login'} replace />;
}

export default function AppRoutes() {
  return (
    <Routes>
      <Route path="/" element={<RootRedirect />} />
      <Route path="/login" element={<LogIn />} />
      {/* Kiosk is not a logged-in screen: it authenticates with the kiosk key (NFR-4.5). */}
      <Route path="/kiosk" element={<ClockKiosk />} />
      <Route path="/not-authorized" element={<NotAuthorized />} />
      {ROUTES.map(({ path, element, roles }) => (
        <Route
          key={path}
          path={path}
          element={
            <RequireRole roles={roles}>
              <Layout>{element}</Layout>
            </RequireRole>
          }
        />
      ))}
      <Route path="*" element={<Navigate to="/" replace />} />
    </Routes>
  );
}
