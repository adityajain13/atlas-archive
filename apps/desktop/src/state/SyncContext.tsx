import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api } from '../api';
import type { SyncState } from '../api/types';
import { formatNumber } from '../lib/format';
import { errorText } from '../lib/errors';

// Phone pacing (spec-sync.md): a sync at start, on coming back to view (30 s apart), 5 s after a library change made
// here, and every 60 s while in view. Only when paired. Automatic runs never show their errors; they show on the link
// and the Sync screen through the state.
export const AUTO_EVERY_MS = 60_000;
export const AUTO_ON_RETURN_MS = 30_000;
export const AUTO_AFTER_CHANGE_MS = 5_000;
// A library change right after a sync is the sync's own, so it does not start another run.
const QUIET_AFTER_SYNC_MS = 3_000;

// A sync of fewer steps than this is over before a notification would be read.
const NOTICE_FROM = 5;

interface SyncCtx {
  state: SyncState | null;
  loadError: string | null;
  refresh: () => Promise<void>;
  // A run the person asked for. Its errors are thrown, for the card to show.
  syncNow: () => Promise<void>;
  // An automatic run soon, on the same pacing as a library change made here. Used when the reader's place moves.
  syncSoon: () => void;
}

const SyncCtxValue = createContext<SyncCtx | null>(null);

export function SyncProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<SyncState | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const stateRef = useRef<SyncState | null>(null);
  const alive = useRef(true);
  const busy = useRef(false);
  const lastAuto = useRef(0);
  const quietUntil = useRef(0);
  const started = useRef(false);
  const changeTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const apply = useCallback((s: SyncState) => {
    stateRef.current = s;
    setState(s);
  }, []);

  const refresh = useCallback(async () => {
    try {
      const s = await api.syncState();
      if (!alive.current) return;
      apply(s);
      setLoadError(null);
    } catch (e) {
      if (alive.current) setLoadError(errorText(e, 'Sync could not be read. Try again.'));
    }
  }, [apply]);

  const syncNow = useCallback(async () => {
    busy.current = true;
    try {
      await api.syncNow();
    } finally {
      busy.current = false;
      quietUntil.current = Date.now() + QUIET_AFTER_SYNC_MS;
      await refresh();
    }
  }, [refresh]);

  // Automatic runs: only for a paired phone, one at a time, and their errors stay quiet.
  const autoSync = useCallback(() => {
    const s = stateRef.current;
    // It could not be read before. Once it can, the first sync follows.
    if (!s) void refresh();
    if (!s || s.role !== 'phone' || s.peers.length === 0 || busy.current) return;
    lastAuto.current = Date.now();
    syncNow().catch(() => {});
  }, [syncNow, refresh]);

  const scheduleSoon = useCallback(() => {
    if (changeTimer.current) clearTimeout(changeTimer.current);
    changeTimer.current = setTimeout(() => {
      changeTimer.current = null;
      autoSync();
    }, AUTO_AFTER_CHANGE_MS);
  }, [autoSync]);

  useEffect(() => {
    alive.current = true;
    void refresh();
    let unlistenState: (() => void) | null = null;
    let unlistenLibrary: (() => void) | null = null;
    void api.onSyncChanged(() => void refresh()).then((u) => {
      unlistenState = u;
    });
    void api.onLibraryChanged(() => {
      const s = stateRef.current;
      if (!s || s.role !== 'phone' || s.peers.length === 0) return;
      // A change that came from a sync (or right after one) is not a change made here.
      if (busy.current || s.activity.kind === 'syncing' || Date.now() < quietUntil.current) return;
      scheduleSoon();
    }).then((u) => {
      unlistenLibrary = u;
    });
    return () => {
      alive.current = false;
      unlistenState?.();
      unlistenLibrary?.();
      if (changeTimer.current) clearTimeout(changeTimer.current);
    };
  }, [refresh, autoSync, scheduleSoon]);

  // The first sync, once the state is known.
  useEffect(() => {
    if (!state || started.current) return;
    started.current = true;
    autoSync();
  }, [state, autoSync]);

  // Every 60 s while the app is in view, and on coming back to view if the last run was 30 s or more ago.
  useEffect(() => {
    const every = setInterval(() => {
      if (document.visibilityState === 'visible') autoSync();
    }, AUTO_EVERY_MS);
    const onVisible = () => {
      if (document.visibilityState === 'visible' && Date.now() - lastAuto.current >= AUTO_ON_RETURN_MS) autoSync();
    };
    document.addEventListener('visibilitychange', onVisible);
    return () => {
      clearInterval(every);
      document.removeEventListener('visibilitychange', onVisible);
    };
  }, [autoSync]);

  // A sync with some work in it goes on when the app is left, with its progress in a notification.
  const shown = useRef(false);
  const activity = state?.role === 'phone' ? state.activity : null;
  const long = activity?.kind === 'syncing' && activity.total >= NOTICE_FROM;
  const pcName = state?.peers.length === 1 ? state.peers[0].name : 'your PC';
  useEffect(() => {
    if (long) {
      shown.current = true;
      window.AtlasAndroid?.syncUpdate?.(`Syncing with ${pcName}`, `${formatNumber(activity.done)} of ${formatNumber(activity.total)}`);
    } else if (shown.current && activity?.kind !== 'connecting') {
      shown.current = false;
      window.AtlasAndroid?.syncEnd?.();
    }
  }, [long, activity?.kind, activity?.done, activity?.total, pcName]);

  const value = useMemo(() => ({ state, loadError, refresh, syncNow, syncSoon: scheduleSoon }), [state, loadError, refresh, syncNow, scheduleSoon]);
  return <SyncCtxValue.Provider value={value}>{children}</SyncCtxValue.Provider>;
}

// Outside a provider (a screen rendered alone in a test) sync is simply not there: nothing is paired and nothing runs.
const NO_SYNC: SyncCtx = { state: null, loadError: null, refresh: async () => {}, syncNow: async () => {}, syncSoon: () => {} };

export function useSync(): SyncCtx {
  return useContext(SyncCtxValue) ?? NO_SYNC;
}
