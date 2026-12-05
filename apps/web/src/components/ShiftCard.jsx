/** @author Yaseen (P3)
 * One shift on one line. Accepts { startsAt, endsAt, stationName, workerName? }.
 */
import { fmtRange } from '../lib/format.js';

export default function ShiftCard({ shift: s }) {
  return (
    <span className="shiftline">
      <strong>{fmtRange(s)}</strong>
      <span className="muted"> · {s.stationName}</span>
      {s.workerName && <span className="muted"> · {s.workerName}</span>}
    </span>
  );
}
export const StateTag = ({ state }) => <span className={`tag tag-${state}`}>{state}</span>;
