/** @author Daniel Skliarov (P1)
 * Kiosk API calls. The kiosk has no session; every call carries the kiosk's
 * own key in the X-Kiosk-Key header (NFR-4.5). Errors are ApiError, as in client.js.
 */
import { ApiError, toApiError } from './client.js';

async function kioskRequest(method, path, key, body) {
  let res;
  try {
    res = await fetch(`/api${path}`, {
      method,
      headers: {
        'X-Kiosk-Key': key,
        ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}),
      },
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
  } catch {
    throw new ApiError(0, 'NETWORK', 'Cannot reach the server.', null);
  }
  const text = await res.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = null; }
  if (!res.ok) throw toApiError(res.status, data);
  return data;
}

/** GET /api/kiosk/me -> { kioskId, stationId, stationCode, stationName } */
export const getKiosk = (key) => kioskRequest('GET', '/kiosk/me', key);

/** POST /api/kiosk/badge-tap -> { action, firstName, minutesLate, durationMinutes, shiftId } */
export const badgeTap = (key, badgeId, stationId) =>
  kioskRequest('POST', '/kiosk/badge-tap', key, { badgeId, stationId });
