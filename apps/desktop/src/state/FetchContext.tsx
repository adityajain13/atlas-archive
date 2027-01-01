import { createContext, useContext, useEffect, useMemo, useRef, type ReactNode } from 'react';
import { useNavigate } from 'react-router-dom';
import { api } from '../api';
import { doneText, fetchNotice } from '../lib/fetchNotice';
import { summarise } from '../lib/fetchRows';
import { isAndroid } from '../lib/platform';
import { useSubscription } from '../lib/useSubscription';
import type { FetchState } from './fetch/types';
import { useOwnLists } from './fetch/useOwnLists';
import { usePdfList } from './fetch/usePdfList';
import { useQueue } from './fetch/useQueue';
import { useImport } from './ImportContext';

const FetchCtx = createContext<FetchState | null>(null);

const CHECKS_FIRST_MS = 20_000;
const CHECKS_EVERY_MS = 10 * 60_000;

// Getting fics from their sites, kept across screens and closed sheets. The work is in state/fetch; this ties it to
// what comes from outside: the clock, a sync, links from other apps, and the phone's notification.
export function FetchProvider({ children }: { children: ReactNode }) {
  const { openSheet, closeSheet, start } = useImport();
  const navigate = useNavigate();
  const own = useOwnLists();
  const { pdfUse, usePdfs } = usePdfList();
  const { rows, more, pdfsUsed, queue } = useQueue(start, own);

  // Times for the checks: a little after start, when the Rust half ticks (every 10 minutes and after a sync), when a
  // sync changes, and every 10 minutes while the window is in view.
  const inView = () => document.visibilityState === 'visible';
  useEffect(() => {
    const first = window.setTimeout(() => void queue.scheduleDue(), CHECKS_FIRST_MS);
    const every = window.setInterval(() => inView() && void queue.scheduleDue(), CHECKS_EVERY_MS);
    const onVisible = () => inView() && queue.pump();
    document.addEventListener('visibilitychange', onVisible);
    queue.askWanted();
    const lists = window.setTimeout(queue.resumeLists, CHECKS_FIRST_MS);
    return () => {
      window.clearTimeout(first);
      window.clearTimeout(lists);
      window.clearInterval(every);
      document.removeEventListener('visibilitychange', onVisible);
    };
  }, [queue]);
  useSubscription(api.onChecksTick, () => void queue.scheduleDue());
  useSubscription(api.onSyncChanged, () => void queue.scheduleDue());
  useSubscription(api.onWantedChanged, queue.wantedChanged);

  // A fic link shared from another app starts at once. The phone also opens the sheet; on the PC the links come from
  // the browser while the app is out of sight or in use for something else, so nothing pops up.
  useSubscription(api.onLinksShared, (text) => {
    if (isAndroid()) openSheet();
    queue.addLinks(text).then(
      ({ series }) => {
        if (!isAndroid() || series.length === 0) return;
        closeSheet();
        navigate(`/mine/series-${series[0]}`);
      },
      () => {},
    );
  });

  // The site window's Cancel (on the phone) cancels the fic in front.
  useSubscription(api.site.onCancelled, queue.cancelCurrent);

  // On the phone a notification shows the progress and keeps the app going out of sight.
  const working = useRef(false);
  useEffect(() => {
    if (!isAndroid()) return;
    const notice = fetchNotice(rows, summarise(rows), more);
    if (notice) {
      working.current = true;
      window.AtlasAndroid?.workUpdate?.(notice.title, notice.text, notice.needsYou);
    } else if (working.current) {
      working.current = false;
      window.AtlasAndroid?.workEnd?.(doneText(rows));
    }
  }, [rows, more]);
  useEffect(() => {
    window.addEventListener('atlas-cancel-all', queue.cancelAll);
    return () => window.removeEventListener('atlas-cancel-all', queue.cancelAll);
  }, [queue]);

  const value = useMemo<FetchState>(
    () => ({
      ...queue,
      rows,
      summary: summarise(rows),
      pdfsUsed,
      refreshWanted: queue.askWanted,
      usePdfs,
      pdfUse,
      lists: own.lists,
      addListed: own.add,
      stopAll: own.stopAll,
    }),
    [queue, rows, pdfsUsed, usePdfs, pdfUse, own.lists, own.add, own.stopAll],
  );

  return <FetchCtx.Provider value={value}>{children}</FetchCtx.Provider>;
}

export function useFetch(): FetchState {
  const ctx = useContext(FetchCtx);
  if (!ctx) throw new Error('useFetch must be used inside FetchProvider');
  return ctx;
}
