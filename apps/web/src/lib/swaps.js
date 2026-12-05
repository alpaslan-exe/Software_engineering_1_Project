/** @author Yaseen (P3)
 * Which buttons a worker sees on a swap, by side and state (FR-4.2, FR-4.4).
 */
export function swapActions(side, state) {
  if (side === 'incoming' && state === 'pending') return ['accept', 'decline'];
  if (side === 'incoming' && state === 'accepted') return ['cancel']; // counterpart may cancel after accepting
  if (side === 'outgoing' && (state === 'pending' || state === 'accepted')) return ['cancel'];
  return [];
}
