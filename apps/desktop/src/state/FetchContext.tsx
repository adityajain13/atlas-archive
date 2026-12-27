import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api, fetchPace } from '../api';
import type { ImportOutcome, LinkView } from '../api/types';
import { errorText } from '../lib/errors';
import { fetchFic, fetchSummary, type FetchDeps, type FicEnd } from '../lib/fetcher';
import { doneText, fetchNotice } from '../lib/fetchNotice';
import { failWaitingOnSite, isFinished, newRow, summarise, type FetchRow, type FetchSummary } from '../lib/fetchRows';
import { isAndroid } from '../lib/platform';
import { useImport } from './ImportContext';

export const NO_LINK = 'No AO3 or FF.net fic link found. Open the fic and copy its address.';

export interface AddResult {
  added: number;
  duplicates: number;
  // Lines that were not fic links.
  skipped: number;
}

interface FetchState {
  rows: FetchRow[];
  summary: FetchSummary;
  // Get the fics in these links. Throws a plain sentence when no fic link is in the text.
  addLinks: (text: string) => Promise<AddResult>;
  cancel: (key: string) => void;
  cancelAll: () => void;
  retry: (key: string) => void;
  checkForNewer: (key: string) => void;
  // Resolves when the choice is saved; throws a plain sentence when it is not.
  decideNewer: (key: string, which: 'new' | 'mine') => Promise<void>;
  clearFinished: () => void;
  showSite: () => void;
  // Gets a missing summary from FF.net, after any fics that are waiting. Resolves to false when the site has none.
  getSummary: (ficId: number, storyUrl: string) => Promise<boolean>;
}

interface SummaryJob {
  ficId: number;
  url: string;
  asked: boolean;
  done: (found: boolean) => void;
  failed: (e: unknown) => void;
}

const FetchCtx = createContext<FetchState | null>(null);

// The fetch queue for pasted links: one fic at a time, in order, kept across screens and closed sheets. Each fic's
// EPUB goes through the normal import, and its result lands in its own row.
export function FetchProvider({ children }: { children: ReactNode }) {
  const { openSheet, start } = useImport();
  const [rows, setRows] = useState<FetchRow[]>([]);
  const rowsRef = useRef<FetchRow[]>([]);
  const busy = useRef(false);
  const current = useRef<{ key: string; abort: AbortController } | null>(null);
  const summaries = useRef<SummaryJob[]>([]);
  const pace = fetchPace();

  const write = useCallback((next: FetchRow[]) => {
    rowsRef.current = next;
    setRows(next);
  }, []);

  const patch = useCallback(
    (key: string, fn: (r: FetchRow) => FetchRow) => {
      write(rowsRef.current.map((r) => (r.key === key ? fn(r) : r)));
    },
    [write],
  );

  const onOutcome = useCallback(
    (key: string, outcomes: ImportOutcome[]) => {
      const o = outcomes[0];
      if (o?.kind === 'added' && key.startsWith('ffnet-')) {
        const url = rowsRef.current.find((r) => r.key === key)?.url;
        // The phone page has no summary, so it is looked up once the fic is safe in the library.
        void api
          .getFic(o.fic_id)
          .then((fic) => {
            if (fic.summary || !url) return;
            summaries.current.push({ ficId: o.fic_id, url, asked: false, done: () => {}, failed: () => {} });
            pumpRef.current();
          })
          .catch(() => {});
      }
      patch(key, (r) => {
        if (!o) return { ...r, state: { status: 'cancelled' } };
        switch (o.kind) {
          case 'added':
            return { ...r, state: { status: 'added', fic_id: o.fic_id, title: o.title, cut: o.cut, review: o.review } };
          case 'already_here':
            return { ...r, state: { status: 'already', fic_id: o.fic_id, title: o.title, removed: false } };
          case 'newer_copy':
            return {
              ...r,
              decided: null,
              state: {
                status: 'newer',
                token: o.token,
                fic_id: o.fic_id,
                title: o.title,
                old_chapters: o.old_chapters,
                new_chapters: o.new_chapters,
              },
            };
          case 'pdf':
            return { ...r, state: { status: 'failed', reason: 'This is a PDF. Reading PDFs comes later.' } };
          case 'failed':
            return { ...r, state: { status: 'failed', reason: o.reason } };
        }
      });
    },
    [patch],
  );

  // Starts the next waiting fic, if none is running. When the queue is empty the site window is closed.
  const pump = useCallback(() => {
    if (busy.current) return;
    const next = rowsRef.current.find((r) => r.state.status === 'waiting');
    const job = next ? undefined : summaries.current.shift();
    if (job) {
      busy.current = true;
      const abort = new AbortController();
      current.current = { key: `summary-${job.ficId}`, abort };
      void fetchSummary(job.url, abort.signal, { site: api.site, pace, readSummary: api.readSummary, asked: job.asked })
        .then(async (summary) => {
          if (summary) await api.updateFic(job.ficId, { summary });
          job.done(summary !== null);
        })
        .catch(job.failed)
        .finally(() => {
          current.current = null;
          busy.current = false;
          pumpRef.current();
        });
      return;
    }
    if (!next) {
      void api.site.close().catch(() => {});
      return;
    }
    busy.current = true;
    const abort = new AbortController();
    current.current = { key: next.key, abort };
    const key = next.key;
    const deps: FetchDeps = {
      begin: api.fetchBegin,
      page: api.fetchPage,
      drop: api.fetchDrop,
      site: api.site,
      pace,
      report: (u) =>
        patch(key, (r) =>
          u.state === 'needs_you'
            ? { ...r, state: { status: 'needs_you' } }
            : { ...r, state: { status: 'working', done: u.done, total: u.total, title: u.title } },
        ),
    };
    const run = async () => {
      patch(key, (r) => ({ ...r, state: { status: 'working', done: 0, total: null, title: null } }));
      const end: FicEnd = await fetchFic({ key, site: next.site, url: next.url }, abort.signal, deps);
      current.current = null;
      if (end.end === 'finished') {
        patch(key, (r) => ({ ...r, state: { status: 'adding' } }));
        void start([end.path], (outcomes) => onOutcome(key, outcomes));
      } else if (end.end === 'failed') {
        patch(key, (r) => ({ ...r, state: { status: 'failed', reason: end.reason } }));
        if (end.blocked) {
          // The site asked us to slow down: the rest of its fics wait for a later try, not this one.
          write(failWaitingOnSite(rowsRef.current, next.site, end.reason));
        }
      } else {
        patch(key, (r) => (r.state.status === 'cancelled' ? r : { ...r, state: { status: 'cancelled' } }));
      }
    };
    void run()
      .catch((e: unknown) => {
        current.current = null;
        patch(key, (r) => ({ ...r, state: { status: 'failed', reason: errorText(e, 'The fic could not be fetched. Try again.') } }));
      })
      .finally(() => {
        busy.current = false;
        pumpRef.current();
      });
  }, [pace, patch, write, start, onOutcome]);

  // The finally block calls the latest pump, so a chain of fics never calls a stale one.
  const pumpRef = useRef(pump);
  pumpRef.current = pump;

  const addLinks = useCallback(
    async (text: string): Promise<AddResult> => {
      const lines = text
        .split(/\r?\n/)
        .map((l) => l.trim())
        .filter(Boolean);
      const views: LinkView[] = await api.parseLinks(text);
      if (views.length === 0) throw new Error(NO_LINK);
      const perLine = await Promise.all(lines.map((l) => api.parseLinks(l)));
      const skipped = perLine.filter((found) => found.length === 0).length;
      const have = new Set(rowsRef.current.map((r) => r.key));
      const fresh = views.filter((v) => !have.has(v.key));
      if (fresh.length > 0) write([...rowsRef.current, ...fresh.map(newRow)]);
      pumpRef.current();
      return { added: fresh.length, duplicates: views.length - fresh.length, skipped };
    },
    [write],
  );

  const cancel = useCallback(
    (key: string) => {
      if (current.current?.key === key) {
        current.current.abort.abort();
        return;
      }
      patch(key, (r) => (r.state.status === 'waiting' ? { ...r, state: { status: 'cancelled' } } : r));
    },
    [patch],
  );

  const cancelAll = useCallback(() => {
    current.current?.abort.abort();
    write(rowsRef.current.map((r) => (r.state.status === 'waiting' ? { ...r, state: { status: 'cancelled' } } : r)));
  }, [write]);

  const retry = useCallback(
    (key: string) => {
      patch(key, (r) => (r.state.status === 'failed' || r.state.status === 'cancelled' ? { ...r, state: { status: 'waiting' } } : r));
      pumpRef.current();
    },
    [patch],
  );

  const checkForNewer = useCallback(
    (key: string) => {
      patch(key, (r) => (r.state.status === 'already' ? { ...r, state: { status: 'waiting' } } : r));
      pumpRef.current();
    },
    [patch],
  );

  const decideNewer = useCallback(
    async (key: string, which: 'new' | 'mine') => {
      const row = rowsRef.current.find((r) => r.key === key);
      if (!row || row.state.status !== 'newer') return;
      const token = row.state.token;
      if (which === 'new') await api.useNewerCopy(token);
      else await api.discardNewerCopy(token);
      patch(key, (r) => ({ ...r, decided: which }));
    },
    [patch],
  );

  const clearFinished = useCallback(() => {
    write(rowsRef.current.filter((r) => !isFinished(r)));
  }, [write]);

  const showSite = useCallback(() => {
    void api.site.show(true).catch(() => {});
  }, []);

  const getSummary = useCallback((ficId: number, storyUrl: string) => {
    return new Promise<boolean>((done, failed) => {
      summaries.current.push({ ficId, url: storyUrl, asked: true, done, failed });
      pumpRef.current();
    });
  }, []);

  // A fic link shared from another app starts at once. The phone also opens the sheet; on the PC the links come from
  // the browser while the app is out of sight or in use for something else, so nothing pops up.
  useEffect(() => {
    let unsubscribe: (() => void) | null = null;
    let disposed = false;
    void api.onLinksShared((text) => {
      if (isAndroid()) openSheet();
      addLinks(text).catch(() => {});
    }).then((u) => {
      if (disposed) u();
      else unsubscribe = u;
    });
    return () => {
      disposed = true;
      unsubscribe?.();
    };
  }, [openSheet, addLinks]);

  // On the phone a notification shows the progress and keeps the app going out of sight.
  const working = useRef(false);
  useEffect(() => {
    if (!isAndroid()) return;
    const notice = fetchNotice(rows, summarise(rows));
    if (notice) {
      working.current = true;
      window.AtlasAndroid?.workUpdate?.(notice.title, notice.text, notice.needsYou);
    } else if (working.current) {
      working.current = false;
      window.AtlasAndroid?.workEnd?.(doneText(rows));
    }
  }, [rows]);

  useEffect(() => {
    const onCancelAll = () => cancelAll();
    window.addEventListener('atlas-cancel-all', onCancelAll);
    return () => window.removeEventListener('atlas-cancel-all', onCancelAll);
  }, [cancelAll]);

  // The site window's Cancel (on the phone) cancels the fic in front.
  useEffect(() => {
    let unsubscribe: (() => void) | null = null;
    let disposed = false;
    void api.site.onCancelled(() => current.current?.abort.abort()).then((u) => {
      if (disposed) u();
      else unsubscribe = u;
    });
    return () => {
      disposed = true;
      unsubscribe?.();
    };
  }, []);

  const value = useMemo<FetchState>(
    () => ({
      rows,
      summary: summarise(rows),
      addLinks,
      cancel,
      cancelAll,
      retry,
      checkForNewer,
      decideNewer,
      clearFinished,
      showSite,
      getSummary,
    }),
    [rows, addLinks, cancel, cancelAll, retry, checkForNewer, decideNewer, clearFinished, showSite, getSummary],
  );

  return <FetchCtx.Provider value={value}>{children}</FetchCtx.Provider>;
}

export function useFetch(): FetchState {
  const ctx = useContext(FetchCtx);
  if (!ctx) throw new Error('useFetch must be used inside FetchProvider');
  return ctx;
}
