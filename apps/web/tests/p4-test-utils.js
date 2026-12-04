/** @author Alpaslan Arslan (P4) */
/** An ApiError-shaped object, as thrown by api/client.js. */
export function apiError(status, code, message, details) {
  return Object.assign(new Error(message), { status, code, details });
}
