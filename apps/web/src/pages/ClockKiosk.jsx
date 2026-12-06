/** @author Daniel Skliarov (P1)
 * ClockKioskUI «boundary» (IR-1.1; UC-02 Clock In, UC-03 Clock Out; kiosk dialog map).
 *
 * A full-screen page on the station's kiosk. The USB badge reader types the
 * badge ID followed by Enter into a hidden, always-focused input (IR-2.1).
 * One tap toggles in/out (FR-2.1.2); the result shows for 5 s, then the prompt
 * returns. The same badge again within 60 s re-shows the last message and
 * records nothing (FR-2.1.7); a different badge interrupts a message (FR-2.1.8).
 * While characters arrive, a line under the panel echoes them ("Badge: B10"),
 * so someone typing a badge by hand can see what they entered; Enter clears it.
 *
 * Set-up: open /kiosk?key=<kiosk key> once. The key is kept in this browser
 * (localStorage) and removed from the address bar.
 */
import { useCallback, useEffect, useRef, useState } from 'react';
import { badgeTap, getKiosk } from '../api/kiosk.js';
import {
  KIOSK_KEY_STORAGE,
  MESSAGE_MS,
  errorMessageFor,
  isRepeatTap,
  messageFor,
} from '../lib/kiosk.js';
import '../styles/p1.css';

function readStoredKey() {
  try {
    const url = new URL(window.location.href);
    const fromUrl = url.searchParams.get('key');
    if (fromUrl) {
      window.localStorage.setItem(KIOSK_KEY_STORAGE, fromUrl);
      url.searchParams.delete('key');
      window.history.replaceState(null, '', url.pathname + url.search);
      return fromUrl;
    }
    return window.localStorage.getItem(KIOSK_KEY_STORAGE) || '';
  } catch {
    return '';
  }
}

function useClock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(id);
  }, []);
  return now;
}

export default function ClockKiosk() {
  const [key, setKey] = useState(readStoredKey);
  const [kiosk, setKiosk] = useState(null);
  const [setupError, setSetupError] = useState('');
  const [message, setMessage] = useState(null);
  const [busy, setBusy] = useState(false);
  const [badge, setBadge] = useState('');
  const inputRef = useRef(null);
  const timerRef = useRef(null);
  const lastTapRef = useRef(null);
  const now = useClock();

  // Load the kiosk's station; a bad or missing key shows the set-up screen.
  useEffect(() => {
    if (!key) return;
    let live = true;
    getKiosk(key)
      .then((k) => { if (live) { setKiosk(k); setSetupError(''); } })
      .catch((e) => {
        if (!live) return;
        setKiosk(null);
        setSetupError(e.code === 'INVALID_KIOSK_KEY' ? 'This kiosk key is not valid.' : e.message);
      });
    return () => { live = false; };
  }, [key]);

  useEffect(() => () => window.clearTimeout(timerRef.current), []);

  const show = useCallback((msg) => {
    window.clearTimeout(timerRef.current);
    setMessage(msg);
    timerRef.current = window.setTimeout(() => setMessage(null), MESSAGE_MS);
  }, []);

  const focusInput = () => inputRef.current?.focus();

  /** ClockKioskUI.tapBadge(badgeId) */
  const tapBadge = async (raw) => {
    const badgeId = raw.trim();
    if (!badgeId || busy || !kiosk) return;
    const at = Date.now();
    if (isRepeatTap(lastTapRef.current, badgeId, at)) {
      show(lastTapRef.current.message); // FR-2.1.7: nothing is recorded
      return;
    }
    setBusy(true);
    let msg;
    try {
      msg = messageFor(await badgeTap(key, badgeId, kiosk.stationId));
    } catch (e) {
      if (e.code === 'INVALID_KIOSK_KEY') {
        setKiosk(null);
        setSetupError('This kiosk key is no longer valid.');
        setBusy(false);
        return;
      }
      msg = errorMessageFor(e);
    }
    lastTapRef.current = { badgeId, at, message: msg };
    show(msg);
    setBusy(false);
  };

  const onSubmit = (e) => {
    e.preventDefault();
    const value = badge;
    setBadge('');
    tapBadge(value);
  };

  if (!kiosk) {
    return (
      <main className="kiosk kiosk-setup">
        <h1>Clock Kiosk set-up</h1>
        {setupError && <p className="note err" role="alert">{setupError}</p>}
        <form
          className="stack"
          onSubmit={(e) => {
            e.preventDefault();
            const value = new FormData(e.currentTarget).get('kioskKey')?.toString().trim();
            if (value) {
              window.localStorage.setItem(KIOSK_KEY_STORAGE, value);
              setKey(value);
            }
          }}
        >
          <label>
            Kiosk key
            <input name="kioskKey" type="password" autoComplete="off" />
          </label>
          <button className="btn" type="submit">Save</button>
        </form>
      </main>
    );
  }

  return (
    <main className="kiosk" onClick={focusInput}>
      <header className="kiosk-top">
        <span className="kiosk-station">{kiosk.stationName}</span>
        <span className="kiosk-clock">
          {now.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })}
        </span>
      </header>
      <section className={`kiosk-panel ${message ? `kiosk-${message.kind}` : ''}`} aria-live="assertive">
        {message ? (
          <>
            <p className="kiosk-title">{message.title}</p>
            <p className="kiosk-detail">{message.detail}</p>
          </>
        ) : (
          <>
            <p className="kiosk-title">Tap your badge</p>
            <p className="kiosk-detail">to clock in or out</p>
          </>
        )}
      </section>
      <p className="kiosk-typed" data-testid="kiosk-typed">
        {badge ? `Badge: ${badge}` : ' '}
      </p>
      <form onSubmit={onSubmit} className="kiosk-input">
        <label>
          <span className="visually-hidden">Badge</span>
          <input
            ref={inputRef}
            value={badge}
            onChange={(e) => setBadge(e.target.value)}
            onBlur={() => window.setTimeout(focusInput, 0)}
            autoFocus
            autoComplete="off"
            aria-label="Badge"
          />
        </label>
      </form>
    </main>
  );
}
