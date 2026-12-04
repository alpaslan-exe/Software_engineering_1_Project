/** @author Yaseen (P3)
 * Route guard. The server still enforces roles (FR-1.4); this only keeps people off screens
 * that would show "Not authorized".
 */
import { Navigate, useLocation } from 'react-router-dom';
import { useAuth } from './AuthContext.jsx';

export default function RequireRole({ roles, children }) {
  const { user, loading } = useAuth();
  const loc = useLocation();
  if (loading) return <p className="center-note">Loading…</p>;
  if (!user) return <Navigate to="/login" state={{ from: loc.pathname }} replace />;
  if (!roles.includes(user.role)) return <Navigate to="/not-authorized" replace />;
  return children;
}
