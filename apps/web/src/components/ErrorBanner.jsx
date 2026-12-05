/** @author Yaseen (P3)
 * Shows any ApiError with its server message (architecture doc §4: the message is user-facing).
 */
export default function ErrorBanner({ error }) {
  if (!error) return null;
  return <p className="note err" role="alert">{error.message || String(error)}</p>;
}
export const OkBanner = ({ text }) => (text ? <p className="note ok" role="status">{text}</p> : null);
export const Empty = ({ children }) => <p className="empty">{children}</p>;
export const Loading = () => <p className="empty">Loading…</p>;
