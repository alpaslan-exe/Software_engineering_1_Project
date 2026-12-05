/** @author Yaseen (P3) */
import { NavLink } from 'react-router-dom';
import { useAuth } from '../auth/AuthContext.jsx';
import { MENU } from '../lib/roles.js';

export default function Layout({ children }) {
  const { user, logout } = useAuth();
  return (
    <div className="shell">
      <aside className="side">
        <div className="brand"><span className="logo">S</span> ShiftDeck</div>
        <nav aria-label="Main">
          {(MENU[user.role] || []).map((m) => (
            <NavLink key={m.to} to={m.to} className={({ isActive }) => (isActive ? 'nav on' : 'nav')}>
              {m.label}
            </NavLink>
          ))}
        </nav>
      </aside>
      <div className="main">
        <header className="top">
          <span className="who">{user.worker?.firstName || user.username} <small>{user.role}</small></span>
          <button className="btn ghost" onClick={logout}>Log out</button>
        </header>
        <main className="content">{children}</main>
      </div>
    </div>
  );
}
