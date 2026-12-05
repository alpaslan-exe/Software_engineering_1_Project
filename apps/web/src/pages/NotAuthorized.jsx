/** @author Yaseen (P3) */
import { Link } from 'react-router-dom';
export default function NotAuthorized() {
  return (
    <div className="center-card">
      <h1>Not authorized</h1>
      <p>Your role can't open this screen.</p>
      <Link className="btn" to="/">Go to your home screen</Link>
    </div>
  );
}
