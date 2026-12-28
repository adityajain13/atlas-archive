import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api } from '../api';
import type { FicSummary } from '../api/types';
import { errorText } from '../lib/errors';

interface LibraryState {
  fics: FicSummary[] | null;
  error: string | null;
  reload: () => Promise<void>;
  reviewCount: number;
  // Unsure typos not answered yet, all fics (the Typos tab's badge).
  typosCount: number;
  // Fics with no fandom (the No fandom tab in Review).
  noFandomCount: number;
}

const LibraryCtx = createContext<LibraryState | null>(null);

// The whole library, loaded once and reloaded when the backend says it changed.
export function LibraryProvider({ children }: { children: ReactNode }) {
  const [fics, setFics] = useState<FicSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const alive = useRef(true);

  const reload = useCallback(async () => {
    try {
      const list = await api.listFics();
      if (alive.current) {
        setFics(list);
        setError(null);
      }
    } catch (e) {
      if (alive.current) setError(errorText(e, 'The library could not be read. Try again.'));
    }
  }, []);

  useEffect(() => {
    alive.current = true;
    void reload();
    let unlisten: (() => void) | null = null;
    void api.onLibraryChanged(() => void reload()).then((u) => {
      unlisten = u;
    });
    return () => {
      alive.current = false;
      unlisten?.();
    };
  }, [reload]);

  const reviewCount = useMemo(() => (fics ?? []).reduce((sum, f) => sum + (f.removed ? 0 : f.review_count), 0), [fics]);

  const typosCount = useMemo(() => (fics ?? []).reduce((sum, f) => sum + (f.removed ? 0 : f.typos_unsure), 0), [fics]);

  const noFandomCount = useMemo(() => (fics ?? []).filter((f) => !f.removed && f.fandoms.length === 0).length, [fics]);

  const value = useMemo(() => ({ fics, error, reload, reviewCount, typosCount, noFandomCount }), [fics, error, reload, reviewCount, typosCount, noFandomCount]);
  return <LibraryCtx.Provider value={value}>{children}</LibraryCtx.Provider>;
}

export function useLibrary(): LibraryState {
  const ctx = useContext(LibraryCtx);
  if (!ctx) throw new Error('useLibrary must be used inside LibraryProvider');
  return ctx;
}
