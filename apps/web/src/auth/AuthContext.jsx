/** @author Yaseen (P3)
 * useAuth() -> { user, loading, login, logout }
 * user = { id, username, role, workerId, worker: { firstName, lastName, hourCap } | null } (GET /api/me)
 */
import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import { api } from '../api/client.js';

const AuthContext = createContext(null);
export const useAuth = () => useContext(AuthContext);

export function AuthProvider({ children }) {
  const [user, setUser] = useState(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    api.get('/me').then(setUser).catch(() => setUser(null)).finally(() => setLoading(false));
    const onExpired = () => setUser(null);
    window.addEventListener('auth:expired', onExpired);
    return () => window.removeEventListener('auth:expired', onExpired);
  }, []);

  const login = useCallback(async (username, password) => {
    // The server answers 200 with the same body as GET /api/me (the user itself);
    // accept a { user } wrapper too, as the architecture doc once described.
    const res = await api.post('/auth/login', { username, password });
    const me = res?.user ?? res;
    setUser(me);
    return me;
  }, []);

  const logout = useCallback(async () => {
    try { await api.post('/auth/logout'); } finally { setUser(null); }
  }, []);

  const value = useMemo(() => ({ user, loading, login, logout }), [user, loading, login, logout]);
  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}
