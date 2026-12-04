/** @author Yaseen (P3)
 * Fetch wrapper (architecture doc §4 and §8): api.get/post/put/patch(path, body) -> JSON,
 * or throws ApiError { status, code, message, details }. Paths are given WITHOUT the /api prefix.
 */
const BASE = '/api';

export class ApiError extends Error {
  constructor(status, code, message, details) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.details = details ?? null;
  }
}

/** Turns a failed response body into an ApiError. Body format: { error: { code, message, details } }. */
export function toApiError(status, data) {
  const e = data && typeof data === 'object' ? data.error : null;
  if (e && typeof e === 'object') return new ApiError(status, e.code || 'UNKNOWN', e.message || `Request failed (${status})`, e.details);
  return new ApiError(status, 'UNKNOWN', `Request failed (${status})`, null);
}

async function request(method, path, body) {
  let res;
  try {
    res = await fetch(BASE + path, {
      method,
      credentials: 'include', // sd_session cookie
      headers: body !== undefined ? { 'Content-Type': 'application/json' } : undefined,
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
  } catch {
    throw new ApiError(0, 'NETWORK', 'Cannot reach the server. Check your connection and try again.', null);
  }
  const text = await res.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = null; }
  if (!res.ok) {
    const err = toApiError(res.status, data);
    // Expired session (NFR-4.3): tell AuthContext to drop the user -> guards redirect to /login.
    if (res.status === 401 && err.code !== 'INVALID_CREDENTIALS' && typeof window !== 'undefined') {
      window.dispatchEvent(new Event('auth:expired'));
    }
    throw err;
  }
  return data;
}

export const api = {
  get: (path) => request('GET', path),
  post: (path, body) => request('POST', path, body ?? {}),
  put: (path, body) => request('PUT', path, body),
  patch: (path, body) => request('PATCH', path, body),
};
