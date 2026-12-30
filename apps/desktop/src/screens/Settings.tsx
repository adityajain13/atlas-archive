import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../api';
import { Notice } from '../components/Notice';
import { Switch } from '../components/Switch';
import { errorText } from '../lib/errors';
import { relativeAgo, syncNeedsLook } from '../lib/sync';
import { useNow } from '../lib/useNow';
import { useSync } from '../state/SyncContext';

const GROUP = 'divide-y divide-line overflow-hidden rounded-2xl border border-line bg-surface';
const ROW = 'flex min-h-14 w-full items-center justify-between gap-4 px-4 py-2 text-left text-base text-text';

function MenuLink({ to, label, value, warn = false }: { to: string; label: string; value?: string; warn?: boolean }) {
  return (
    <Link to={to} className={`${ROW} hover:bg-line/40`}>
      <span className="shrink-0">{label}</span>
      <span className="flex min-w-0 items-center gap-2">
        {value && <span className={`truncate text-sm lg:text-base ${warn ? 'text-warnLight' : 'text-muted'}`}>{value}</span>}
        <span aria-hidden="true" className="text-muted">
          ›
        </span>
      </span>
    </Link>
  );
}

// The menu of settings. A row opens its own page; a switch is answered here.
export function Settings() {
  const { state } = useSync();
  const now = useNow(30_000);
  const [canadian, setCanadian] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    api.spelling().then(setCanadian, () => {});
  }, []);

  const toggleSpelling = async () => {
    const on = !canadian;
    setCanadian(on);
    setError(null);
    try {
      await api.spellingSet(on);
    } catch (e) {
      setCanadian(!on);
      setError(errorText(e, 'The spelling could not be changed. Try again.'));
    }
  };

  const peer = state?.peers[0];
  const look = state ? syncNeedsLook(state) : false;
  const synced = !state ? undefined : look ? 'Needs a look' : !peer ? 'Not connected' : peer.last_sync ? `Synced ${relativeAgo(peer.last_sync, now)}` : 'Not synced yet';

  return (
    <div className="flex flex-col gap-6 lg:max-w-2xl">
      <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Settings</h1>
      {error && <Notice>{error}</Notice>}
      <div className={GROUP}>
        <MenuLink to="/settings/reading" label="Reading" value="Font, size, theme" />
        {canadian !== null && (
          <div className={ROW}>
            <div>
              <p id="canadian-label">Canadian spelling</p>
              <p className="text-sm text-muted">Shows color as colour and gray as grey. Names keep their spelling.</p>
            </div>
            <Switch on={canadian} labelledBy="canadian-label" onChange={() => void toggleSpelling()} />
          </div>
        )}
      </div>
      <div className={GROUP}>
        <MenuLink to="/sync" label={state?.role === 'pc' ? 'Sync and Kobo' : 'Sync'} value={synced} warn={look} />
      </div>
      <p className="text-sm text-muted">Fanfiction Archive {__APP_VERSION__}</p>
    </div>
  );
}
