import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import type { BackupInfo, BackupView } from '../api/types';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { Loading } from '../components/Loading';
import { Notice } from '../components/Notice';
import { SettingsBack } from '../components/SettingsBack';
import { Spinner } from '../components/Spinner';
import { btnDangerText, btnPrimary, btnSecondary } from '../components/ui';
import { errorText } from '../lib/errors';
import { plural } from '../lib/format';
import { relativeAgo } from '../lib/sync';
import { useNow } from '../lib/useNow';
import { useSubscription } from '../lib/useSubscription';

const sizeText = (bytes: number) => (bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(bytes / 1e6))} MB`);

// Backups of the whole library, on the PC: a folder once, and then one a week by itself.
export function Backup() {
  const now = useNow(30_000);
  const [view, setView] = useState<BackupView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [found, setFound] = useState<BackupInfo | null>(null);
  const load = useCallback(() => {
    api.backupState().then(setView, (e: unknown) => setError(errorText(e, 'The backups could not be read.')));
  }, []);
  useEffect(load, [load]);
  useSubscription(api.onBackupChanged, load);

  const run = async (work: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await work();
      load();
    } catch (e) {
      setError(errorText(e, 'That did not work. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  if (!view && !error) return <Loading label="Loading the backups" />;
  const on = Boolean(view?.folder);
  return (
    <div className="flex flex-col gap-8 lg:max-w-2xl">
      <header>
        <SettingsBack />
        <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Backup</h1>
        <p className="mt-2 text-sm text-muted lg:text-base">Everything in one file: your fics, your answers and edits, shelves, bookmarks and places.</p>
      </header>
      {error && <Notice>{error}</Notice>}
      {view && (
        <section className="flex flex-col gap-4 rounded-2xl border border-line bg-surface p-6">
          {on ? (
            <>
              <div>
                <p className="text-base font-medium">Once a week, by itself</p>
                <p className="mt-1 text-sm text-muted [overflow-wrap:anywhere] lg:text-base">In {view.folder}. The newest four are kept.</p>
              </div>
              <p aria-live="polite" className="flex items-center gap-2 text-base">
                {view.running ? (
                  <>
                    <Spinner /> Backing up
                  </>
                ) : view.last_at ? (
                  `Last backup ${relativeAgo(new Date(view.last_at * 1000).toISOString(), now)}${view.last_bytes ? `, ${sizeText(view.last_bytes)}` : ''}`
                ) : (
                  'No backup yet'
                )}
              </p>
              {view.problem && !view.running && <Notice>{view.problem} The app tries again every hour.</Notice>}
              <div className="flex flex-wrap items-center gap-3">
                <button type="button" disabled={busy || view.running} onClick={() => void run(api.backupNow)} className={btnPrimary}>
                  Back up now
                </button>
                <button type="button" disabled={busy || view.running} onClick={() => void run(api.backupPickFolder)} className={btnSecondary}>
                  Another folder
                </button>
                <button type="button" disabled={busy} onClick={() => void run(api.backupOff)} className={btnDangerText}>
                  Stop backups
                </button>
              </div>
            </>
          ) : (
            <>
              <p className="text-base">Choose a folder, and the app makes a backup there every week. A folder on another drive, or one that OneDrive or Dropbox keeps, is safe even if this PC is not.</p>
              <button type="button" disabled={busy} onClick={() => void run(api.backupPickFolder)} className={`${btnPrimary} self-start`}>
                Choose a folder
              </button>
            </>
          )}
        </section>
      )}
      <section className="flex flex-col items-start gap-4 rounded-2xl border border-line bg-surface p-6">
        <div>
          <h2 className="text-base font-medium">Go back to a backup</h2>
          <p className="mt-1 text-sm text-muted lg:text-base">The library becomes what it was then. The one you have now is kept in a folder beside it.</p>
        </div>
        <button type="button" disabled={busy || view?.running} onClick={() => void run(async () => setFound(await api.restorePick()))} className={btnSecondary}>
          {busy ? 'One moment' : 'Choose a backup'}
        </button>
      </section>
      <ConfirmDialog
        open={found !== null}
        title="Go back to this backup?"
        message={`It holds ${plural(found?.fics ?? 0, 'fic', 'fics')}${found && found.missing > 0 ? `, and the file of ${plural(found.missing, 'fic', 'fics')} is not in it` : ''}. What you did since then is not in the library any more, though the next sync brings back what your phone still has. The app starts again.`}
        confirmLabel="Go back to it"
        busy={busy}
        onConfirm={() => void run(api.restoreStart)}
        onCancel={() => {
          setFound(null);
          void api.restoreDrop().catch(() => {});
        }}
      />
    </div>
  );
}
