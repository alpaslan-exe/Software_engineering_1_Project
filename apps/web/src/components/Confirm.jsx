/** @author Yaseen (P3)
 * Small confirm dialog for risky actions (cancel, deny, approve). Renders nothing while closed.
 */
export default function Confirm({ open, title, children, confirmLabel = 'Confirm', cancelLabel = 'Cancel', busy = false, onConfirm, onCancel }) {
  if (!open) return null;
  return (
    <div className="modal" role="presentation">
      <div className="modal-box" role="dialog" aria-modal="true" aria-label={title}>
        <h2>{title}</h2>
        {children}
        <div className="row">
          <button type="button" className="btn ghost" onClick={onCancel} disabled={busy}>{cancelLabel}</button>
          <button type="button" className="btn" onClick={onConfirm} disabled={busy}>{confirmLabel}</button>
        </div>
      </div>
    </div>
  );
}
