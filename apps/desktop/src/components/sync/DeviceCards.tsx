import { useEffect, useState, type FormEvent } from 'react';
import { api } from '../../api';
import type { SyncPeer, SyncState } from '../../api/types';
import { ConfirmDialog } from '../ConfirmDialog';
import { Notice } from '../Notice';
import { btnPrimary, btnSecondary, fieldCls } from '../ui';
import { errorText } from '../../lib/errors';
import { lastSyncedText, resultWords } from '../../lib/sync';
import { useNow } from '../../lib/useNow';
import { useSync } from '../../state/SyncContext';
import { CARD, H2, LABEL } from './styles';

// The name of this device, editable. Used on the other device's list of PCs and phones.
export function NameCard({ name, onError }: { name: string; onError: (m: string | null) => void }) {
  const { refresh } = useSync();
  const [value, setValue] = useState(name);
  const [saving, setSaving] = useState(false);
  useEffect(() => setValue(name), [name]);

  const save = async (e: FormEvent) => {
    e.preventDefault();
    setSaving(true);
    onError(null);
    try {
      await api.syncSetDeviceName(value.trim());
      await refresh();
    } catch (err) {
      onError(errorText(err, 'The name could not be saved. Try again.'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <section aria-labelledby="device-name" className={CARD}>
      <h2 id="device-name" className={H2}>
        Name
      </h2>
      <form onSubmit={save} className="mt-4 flex flex-col gap-3 sm:flex-row sm:items-end">
        <label className="flex min-w-0 flex-1 flex-col gap-2">
          <span className={LABEL}>This device</span>
          <input className={fieldCls} value={value} maxLength={60} onChange={(e) => setValue(e.target.value)} />
        </label>
        <button type="submit" disabled={saving || value.trim() === '' || value.trim() === name} className={btnSecondary}>
          Save name
        </button>
      </form>
    </section>
  );
}

// One paired device: what it last did, and what to do with it.
export function PeerCard({ peer, state, onError, canSyncNow }: { peer: SyncPeer; state: SyncState; onError: (m: string | null) => void; canSyncNow: boolean }) {
  const { refresh, syncNow } = useSync();
  const now = useNow(30_000);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [runError, setRunError] = useState<string | null>(null);
  const syncing = state.activity.kind === 'syncing';
  const activityError = state.activity.kind === 'error' ? state.activity.message : null;
  const headingId = `peer-${peer.id}`;
  const result = resultWords(peer.last_result);
  const shownError = runError ?? activityError;

  const runNow = async () => {
    setBusy(true);
    setRunError(null);
    try {
      await syncNow();
    } catch (e) {
      setRunError(errorText(e, 'Sync stopped. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  const disconnect = async () => {
    setConfirming(false);
    onError(null);
    try {
      await api.syncForget(peer.id);
      await refresh();
    } catch (e) {
      onError(errorText(e, 'The connection could not be removed. Try again.'));
    }
  };

  return (
    <section aria-labelledby={headingId} className={CARD}>
      <h2 id={headingId} title={peer.name} className={`${H2} truncate`}>
        {peer.name}
      </h2>
      <p className="mt-2 text-sm text-muted lg:text-base">{peer.last_sync ? lastSyncedText(peer, now) : 'Not synced yet'}</p>
      {result && <p className="mt-1 text-sm text-text lg:text-base">{result}</p>}
      {syncing && (
        <p role="status" className="mt-3 text-sm text-mossLight lg:text-base">
          Syncing {state.activity.done.toLocaleString('en-US')} of {state.activity.total.toLocaleString('en-US')}
        </p>
      )}
      {shownError && !syncing && (
        <div className="mt-3">
          <Notice>{shownError}</Notice>
        </div>
      )}
      <div className="mt-5 flex flex-wrap gap-2">
        {canSyncNow && (
          <button type="button" disabled={busy || syncing} onClick={() => void runNow()} className={btnPrimary}>
            {shownError ? 'Try again' : 'Sync now'}
          </button>
        )}
        <button type="button" onClick={() => setConfirming(true)} className={btnSecondary}>
          Disconnect
        </button>
      </div>
      <ConfirmDialog
        open={confirming}
        title={`Disconnect ${peer.name}?`}
        message="Fics stay on both. They just stop syncing."
        confirmLabel="Disconnect"
        danger
        onConfirm={() => void disconnect()}
        onCancel={() => setConfirming(false)}
      />
    </section>
  );
}
