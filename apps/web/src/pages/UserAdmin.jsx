/** @author Alpaslan Arslan (P4) */
/**
 * UserAdminUI «boundary» (IR-1.9, UC-22, UC-23).
 * Accounts: create, disable / enable, link to a worker record (FR-1.5–1.7).
 * Worker records: add, edit, active / inactive (FR-1.9, 1.9.1, 1.10).
 * Weekly hour caps, edited in place (FR-5.2). Manager only.
 * Password reset (FR-1.8) is v1 and not offered here.
 */
import { useCallback, useEffect, useMemo, useState } from 'react';
import { api } from '../api/client.js';
import '../styles/p4.css';

const ROLES = ['worker', 'supervisor', 'manager'];
const CAP_ERROR = 'The weekly hour cap must be between 1 and 80 hours.';

/** Returns an error message for an hour cap typed by the manager, or ''. */
export function capError(value) {
  if (value === '' || value === null || value === undefined) return '';
  const n = Number(value);
  return Number.isInteger(n) && n >= 1 && n <= 80 ? '' : CAP_ERROR;
}

function initials(name) {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((p) => p[0].toUpperCase())
    .join('');
}

function cap(hours) {
  return hours == null ? '—' : `${hours} h`;
}

export default function UserAdmin() {
  const [accounts, setAccounts] = useState([]);
  const [workers, setWorkers] = useState([]);
  const [tab, setTab] = useState('accounts');
  const [search, setSearch] = useState('');
  const [roleFilter, setRoleFilter] = useState('all');
  const [statusFilter, setStatusFilter] = useState('all');
  const [dialog, setDialog] = useState(null);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');

  const load = useCallback(async () => {
    try {
      const [a, w] = await Promise.all([api.get('/accounts'), api.get('/workers')]);
      setAccounts(a);
      setWorkers(w);
    } catch (err) {
      setError(err.message);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const workerById = useMemo(() => new Map(workers.map((w) => [w.id, w])), [workers]);
  const accountById = useMemo(() => new Map(accounts.map((a) => [a.id, a])), [accounts]);

  const stats = useMemo(() => {
    const by = (r) => accounts.filter((a) => a.role === r).length;
    const active = accounts.filter((a) => a.active).length;
    return {
      total: accounts.length,
      active,
      disabled: accounts.length - active,
      breakdown: `${by('worker')} workers · ${by('supervisor')} supervisors · ${by('manager')} managers`,
    };
  }, [accounts]);

  const q = search.trim().toLowerCase();
  const shownAccounts = accounts.filter((a) => {
    const w = a.workerId ? workerById.get(a.workerId) : null;
    const text = [a.username, w && `${w.firstName} ${w.lastName}`, w?.badgeId].filter(Boolean).join(' ').toLowerCase();
    return (
      (!q || text.includes(q)) &&
      (roleFilter === 'all' || a.role === roleFilter) &&
      (statusFilter === 'all' || (statusFilter === 'active') === a.active)
    );
  });
  const shownWorkers = workers.filter((w) => {
    const text = `${w.firstName} ${w.lastName} ${w.badgeId} ${w.email}`.toLowerCase();
    return (!q || text.includes(q)) && (statusFilter === 'all' || (statusFilter === 'active') === w.active);
  });

  /** Runs a change, shows its outcome and reloads both lists. */
  async function run(change, done) {
    setError('');
    setNotice('');
    try {
      await change();
      if (done) setNotice(done);
      await load();
      return true;
    } catch (err) {
      setError(err.message);
      return false;
    }
  }

  const setAccountActive = (a, active) =>
    run(() => api.patch(`/accounts/${a.id}`, { active }), `${a.username} is ${active ? 'enabled' : 'disabled'}.`);

  const setWorkerActive = (w, active) =>
    run(
      () => api.patch(`/workers/${w.id}`, { active }),
      `${w.firstName} ${w.lastName} is ${active ? 'active' : 'inactive'}.`,
    );

  const saveCap = (w, hours) =>
    run(
      () => api.patch(`/workers/${w.id}`, { hourCap: hours === '' ? null : Number(hours) }),
      `Hour cap saved for ${w.firstName} ${w.lastName}.`,
    );

  return (
    <section className="p4-page">
      <header className="p4-page__head p4-page__head--split">
        <div>
          <p className="p4-eyebrow">User admin</p>
          <h1>Accounts and hour caps</h1>
          <p className="p4-muted">Create accounts and worker records, link them, and set weekly hour caps.</p>
        </div>
        <div className="p4-actions">
          <button className="p4-btn" onClick={() => setDialog({ kind: 'worker' })}>
            Add worker
          </button>
          <button className="p4-btn p4-btn--primary" onClick={() => setDialog({ kind: 'account' })}>
            Create account
          </button>
        </div>
      </header>

      <div className="p4-stats">
        <div className="p4-card p4-stat p4-stat--accent">
          <span>Accounts</span>
          <strong>{stats.total}</strong>
          <small>{stats.breakdown}</small>
        </div>
        <div className="p4-card p4-stat">
          <span>Active</span>
          <strong>{stats.active}</strong>
          <small>Can log in</small>
        </div>
        <div className="p4-card p4-stat">
          <span>Disabled</span>
          <strong>{stats.disabled}</strong>
          <small>Blocked from log-in</small>
        </div>
      </div>

      {error && (
        <p className="p4-error" role="alert">
          {error}
        </p>
      )}
      {notice && (
        <p className="p4-notice" role="status">
          {notice}
        </p>
      )}

      <div className="p4-card p4-table-card">
        <div className="p4-tabs" role="tablist">
          <button role="tab" aria-selected={tab === 'accounts'} onClick={() => setTab('accounts')}>
            Accounts
          </button>
          <button role="tab" aria-selected={tab === 'workers'} onClick={() => setTab('workers')}>
            Worker records
          </button>
        </div>
        <div className="p4-filters">
          <input
            type="search"
            placeholder="Search name, username or badge ID"
            aria-label="Search"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
          {tab === 'accounts' && (
            <select aria-label="Role" value={roleFilter} onChange={(e) => setRoleFilter(e.target.value)}>
              <option value="all">All roles</option>
              {ROLES.map((r) => (
                <option key={r} value={r}>
                  {r[0].toUpperCase() + r.slice(1)}
                </option>
              ))}
            </select>
          )}
          <select aria-label="Status" value={statusFilter} onChange={(e) => setStatusFilter(e.target.value)}>
            <option value="all">All statuses</option>
            <option value="active">Active</option>
            <option value="inactive">{tab === 'accounts' ? 'Disabled' : 'Inactive'}</option>
          </select>
        </div>

        {tab === 'accounts' ? (
          <AccountsTable
            accounts={shownAccounts}
            workerById={workerById}
            onLink={(a) => setDialog({ kind: 'link', account: a })}
            onEditWorker={(w) => setDialog({ kind: 'worker', worker: w })}
            onSetActive={setAccountActive}
            onSaveCap={saveCap}
          />
        ) : (
          <WorkersTable
            workers={shownWorkers}
            accountById={accountById}
            onEdit={(w) => setDialog({ kind: 'worker', worker: w })}
            onSetActive={setWorkerActive}
            onSaveCap={saveCap}
          />
        )}
        <p className="p4-muted p4-table-foot">
          {tab === 'accounts'
            ? `Showing ${shownAccounts.length} of ${accounts.length} accounts`
            : `Showing ${shownWorkers.length} of ${workers.length} worker records`}
        </p>
      </div>

      {dialog?.kind === 'account' && (
        <AccountDialog
          workers={workers}
          onClose={() => setDialog(null)}
          onSaved={async (msg) => {
            setDialog(null);
            setNotice(msg);
            await load();
          }}
        />
      )}
      {dialog?.kind === 'worker' && (
        <WorkerDialog
          worker={dialog.worker}
          onClose={() => setDialog(null)}
          onSaved={async (msg) => {
            setDialog(null);
            setNotice(msg);
            await load();
          }}
        />
      )}
      {dialog?.kind === 'link' && (
        <LinkDialog
          account={dialog.account}
          workers={workers}
          onClose={() => setDialog(null)}
          onSaved={async (msg) => {
            setDialog(null);
            setNotice(msg);
            await load();
          }}
        />
      )}
    </section>
  );
}

function StatusPill({ active, off = 'Disabled' }) {
  return <span className={`p4-pill ${active ? 'p4-pill--active' : 'p4-pill--off'}`}>{active ? 'Active' : off}</span>;
}

/** Weekly hour cap shown as "32 h" with an in-place editor (UC-23). */
function CapCell({ worker, onSave }) {
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState('');
  const [err, setErr] = useState('');
  const name = `${worker.firstName} ${worker.lastName}`;

  if (!editing) {
    return (
      <span className="p4-cap">
        {cap(worker.hourCap)}
        <button
          className="p4-icon-btn"
          aria-label={`Edit hour cap for ${name}`}
          onClick={() => {
            setValue(worker.hourCap ?? '');
            setErr('');
            setEditing(true);
          }}
        >
          ✎
        </button>
      </span>
    );
  }

  async function save(e) {
    e.preventDefault();
    const msg = value === '' ? CAP_ERROR : capError(value);
    if (msg) {
      setErr(msg);
      return;
    }
    if (await onSave(worker, value)) setEditing(false);
  }

  return (
    <form className="p4-cap-form" onSubmit={save} noValidate>
      <input
        type="number"
        min={1}
        max={80}
        aria-label={`Hour cap for ${name}`}
        value={value}
        onChange={(e) => setValue(e.target.value)}
        autoFocus
      />
      <button className="p4-btn p4-btn--small p4-btn--primary">Save</button>
      <button type="button" className="p4-btn p4-btn--small" onClick={() => setEditing(false)}>
        Cancel
      </button>
      {err && (
        <span className="p4-field-error" role="alert">
          {err}
        </span>
      )}
    </form>
  );
}

function RowMenu({ label, items }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="p4-menu">
      <button className="p4-icon-btn" aria-haspopup="menu" aria-expanded={open} aria-label={label} onClick={() => setOpen((o) => !o)}>
        ⋯
      </button>
      {open && (
        <ul className="p4-menu__list" role="menu" onMouseLeave={() => setOpen(false)}>
          {items.map((item) => (
            <li key={item.label} role="none">
              <button
                role="menuitem"
                className={item.danger ? 'p4-danger' : ''}
                onClick={() => {
                  setOpen(false);
                  item.onClick();
                }}
              >
                {item.label}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function AccountsTable({ accounts, workerById, onLink, onEditWorker, onSetActive, onSaveCap }) {
  if (accounts.length === 0) return <p className="p4-muted p4-empty">No accounts match.</p>;
  return (
    <div className="p4-table-wrap">
      <table className="p4-table">
        <thead>
          <tr>
            <th>Name / username</th>
            <th>Role</th>
            <th>Linked worker</th>
            <th>Badge ID</th>
            <th>Weekly hour cap</th>
            <th>Status</th>
            <th aria-label="Actions" />
          </tr>
        </thead>
        <tbody>
          {accounts.map((a) => {
            const w = a.workerId ? workerById.get(a.workerId) : null;
            const name = w ? `${w.firstName} ${w.lastName}` : a.username;
            const items = [{ label: 'Link to worker', onClick: () => onLink(a) }];
            if (w) items.unshift({ label: 'Edit worker record', onClick: () => onEditWorker(w) });
            items.push(
              a.active
                ? { label: 'Disable account', danger: true, onClick: () => onSetActive(a, false) }
                : { label: 'Enable account', onClick: () => onSetActive(a, true) },
            );
            return (
              <tr key={a.id} className={a.active ? '' : 'p4-row--off'}>
                <td>
                  <div className="p4-person">
                    <span className="p4-avatar" aria-hidden="true">
                      {initials(name)}
                    </span>
                    <div>
                      <strong>{name}</strong>
                      <small>{a.username}</small>
                    </div>
                  </div>
                </td>
                <td>
                  <span className="p4-pill">{a.role[0].toUpperCase() + a.role.slice(1)}</span>
                </td>
                <td>
                  {w ? (
                    `${w.firstName} ${w.lastName}`
                  ) : a.role === 'worker' ? (
                    <button className="p4-link p4-warn" onClick={() => onLink(a)}>
                      Not linked · Link to a worker
                    </button>
                  ) : (
                    '—'
                  )}
                </td>
                <td>{w ? w.badgeId : '—'}</td>
                <td>{w ? <CapCell worker={w} onSave={onSaveCap} /> : '—'}</td>
                <td>
                  <StatusPill active={a.active} />
                </td>
                <td>
                  <RowMenu label={`Actions for ${a.username}`} items={items} />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

function WorkersTable({ workers, accountById, onEdit, onSetActive, onSaveCap }) {
  if (workers.length === 0) return <p className="p4-muted p4-empty">No worker records match.</p>;
  return (
    <div className="p4-table-wrap">
      <table className="p4-table">
        <thead>
          <tr>
            <th>Name / email</th>
            <th>Badge ID</th>
            <th>Weekly hour cap</th>
            <th>Account</th>
            <th>Status</th>
            <th aria-label="Actions" />
          </tr>
        </thead>
        <tbody>
          {workers.map((w) => {
            const name = `${w.firstName} ${w.lastName}`;
            const account = w.accountId ? accountById.get(w.accountId) : null;
            return (
              <tr key={w.id} className={w.active ? '' : 'p4-row--off'}>
                <td>
                  <div className="p4-person">
                    <span className="p4-avatar" aria-hidden="true">
                      {initials(name)}
                    </span>
                    <div>
                      <strong>{name}</strong>
                      <small>{w.email}</small>
                    </div>
                  </div>
                </td>
                <td>{w.badgeId}</td>
                <td>
                  <CapCell worker={w} onSave={onSaveCap} />
                </td>
                <td>{account ? account.username : '—'}</td>
                <td>
                  <StatusPill active={w.active} off="Inactive" />
                </td>
                <td>
                  <RowMenu
                    label={`Actions for ${name}`}
                    items={[
                      { label: 'Edit worker record', onClick: () => onEdit(w) },
                      w.active
                        ? { label: 'Mark inactive', danger: true, onClick: () => onSetActive(w, false) }
                        : { label: 'Mark active', onClick: () => onSetActive(w, true) },
                    ]}
                  />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

function Dialog({ title, onClose, children }) {
  return (
    <div className="p4-overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="p4-card p4-dialog" role="dialog" aria-modal="true" aria-label={title}>
        <div className="p4-dialog__head">
          <h2>{title}</h2>
          <button className="p4-icon-btn" aria-label="Close" onClick={onClose}>
            ×
          </button>
        </div>
        {children}
      </div>
    </div>
  );
}

/** FR-1.5 (+ optional FR-1.7 link in the same step). */
function AccountDialog({ workers, onClose, onSaved }) {
  const [form, setForm] = useState({ username: '', password: '', role: 'worker', workerId: '' });
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const free = workers.filter((w) => !w.accountId);
  const set = (f) => (e) => setForm((s) => ({ ...s, [f]: e.target.value }));

  async function submit(e) {
    e.preventDefault();
    setError('');
    setBusy(true);
    try {
      const account = await api.post('/accounts', {
        username: form.username.trim(),
        password: form.password,
        role: form.role,
      });
      if (form.workerId) {
        await api.patch(`/accounts/${account.id}`, { workerId: Number(form.workerId) });
      }
      await onSaved(`Account ${account.username} created.`);
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog title="Create account" onClose={onClose}>
      <form className="p4-form" onSubmit={submit} noValidate>
        {error && (
          <p className="p4-error" role="alert">
            {error}
          </p>
        )}
        <label className="p4-field">
          <span>Username</span>
          <input name="username" autoComplete="off" value={form.username} onChange={set('username')} />
        </label>
        <label className="p4-field">
          <span>Initial password</span>
          <input name="password" type="password" autoComplete="new-password" value={form.password} onChange={set('password')} />
        </label>
        <label className="p4-field">
          <span>Role</span>
          <select name="role" value={form.role} onChange={set('role')}>
            {ROLES.map((r) => (
              <option key={r} value={r}>
                {r[0].toUpperCase() + r.slice(1)}
              </option>
            ))}
          </select>
        </label>
        <label className="p4-field">
          <span>Link to worker record (optional)</span>
          <select name="workerId" value={form.workerId} onChange={set('workerId')}>
            <option value="">Not linked</option>
            {free.map((w) => (
              <option key={w.id} value={w.id}>
                {w.firstName} {w.lastName} ({w.badgeId})
              </option>
            ))}
          </select>
        </label>
        <div className="p4-dialog__foot">
          <button type="button" className="p4-btn" onClick={onClose}>
            Cancel
          </button>
          <button className="p4-btn p4-btn--primary" disabled={busy || !form.username || !form.password}>
            Create account
          </button>
        </div>
      </form>
    </Dialog>
  );
}

/** FR-1.9, 1.9.1 (add or edit), FR-5.2 (hour cap). */
function WorkerDialog({ worker, onClose, onSaved }) {
  const editing = Boolean(worker);
  const [form, setForm] = useState({
    firstName: worker?.firstName ?? '',
    lastName: worker?.lastName ?? '',
    email: worker?.email ?? '',
    badgeId: worker?.badgeId ?? '',
    hourCap: worker?.hourCap ?? '',
  });
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const set = (f) => (e) => setForm((s) => ({ ...s, [f]: e.target.value }));

  async function submit(e) {
    e.preventDefault();
    setError('');
    const capMsg = capError(form.hourCap);
    if (capMsg) {
      setError(capMsg);
      return;
    }
    const body = {
      firstName: form.firstName.trim(),
      lastName: form.lastName.trim(),
      email: form.email.trim(),
      badgeId: form.badgeId.trim(),
      hourCap: form.hourCap === '' ? null : Number(form.hourCap),
    };
    setBusy(true);
    try {
      if (editing) await api.patch(`/workers/${worker.id}`, body);
      else await api.post('/workers', body);
      await onSaved(`${editing ? 'Saved' : 'Added'} ${body.firstName} ${body.lastName}.`);
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog title={editing ? 'Edit worker record' : 'Add worker'} onClose={onClose}>
      <form className="p4-form" onSubmit={submit} noValidate>
        {error && (
          <p className="p4-error" role="alert">
            {error}
          </p>
        )}
        <div className="p4-form__row">
          <label className="p4-field">
            <span>First name</span>
            <input name="firstName" value={form.firstName} onChange={set('firstName')} />
          </label>
          <label className="p4-field">
            <span>Last name</span>
            <input name="lastName" value={form.lastName} onChange={set('lastName')} />
          </label>
        </div>
        <label className="p4-field">
          <span>Email</span>
          <input name="email" type="email" value={form.email} onChange={set('email')} />
        </label>
        <div className="p4-form__row">
          <label className="p4-field">
            <span>Badge ID</span>
            <input name="badgeId" value={form.badgeId} onChange={set('badgeId')} />
          </label>
          <label className="p4-field">
            <span>Weekly hour cap</span>
            <input name="hourCap" type="number" min={1} max={80} value={form.hourCap} onChange={set('hourCap')} />
          </label>
        </div>
        <div className="p4-dialog__foot">
          <button type="button" className="p4-btn" onClick={onClose}>
            Cancel
          </button>
          <button className="p4-btn p4-btn--primary" disabled={busy}>
            {editing ? 'Save' : 'Add worker'}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

/** FR-1.7: link an account to one worker record, or unlink it. */
function LinkDialog({ account, workers, onClose, onSaved }) {
  const [workerId, setWorkerId] = useState(account.workerId ? String(account.workerId) : '');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const choices = workers.filter((w) => !w.accountId || w.accountId === account.id);

  async function submit(e) {
    e.preventDefault();
    setError('');
    setBusy(true);
    try {
      await api.patch(`/accounts/${account.id}`, { workerId: workerId ? Number(workerId) : null });
      const w = workers.find((x) => String(x.id) === workerId);
      await onSaved(w ? `${account.username} is linked to ${w.firstName} ${w.lastName}.` : `${account.username} is not linked.`);
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog title={`Link ${account.username} to a worker`} onClose={onClose}>
      <form className="p4-form" onSubmit={submit}>
        {error && (
          <p className="p4-error" role="alert">
            {error}
          </p>
        )}
        <label className="p4-field">
          <span>Worker record</span>
          <select name="workerId" value={workerId} onChange={(e) => setWorkerId(e.target.value)}>
            <option value="">Not linked</option>
            {choices.map((w) => (
              <option key={w.id} value={w.id}>
                {w.firstName} {w.lastName} ({w.badgeId}){w.active ? '' : ' · inactive'}
              </option>
            ))}
          </select>
        </label>
        <p className="p4-muted">Each worker record can be linked to one account.</p>
        <div className="p4-dialog__foot">
          <button type="button" className="p4-btn" onClick={onClose}>
            Cancel
          </button>
          <button className="p4-btn p4-btn--primary" disabled={busy}>
            Save link
          </button>
        </div>
      </form>
    </Dialog>
  );
}
