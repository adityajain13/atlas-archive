import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api, fetchPace } from '../api';
import type { CheckReason, CheckResult, DueCheck, ImportOutcome, LinkView, ListedFic } from '../api/types';
import { errorText } from '../lib/errors';
import { fetchFic, fetchSummary, GONE, REAL_PACE, TOO_LONG, type FetchDeps, type FicEnd } from '../lib/fetcher';
import { gapAfterCheck, runCheck, type CheckDeps, type CheckRun } from '../lib/checks';
import { doneText, fetchNotice } from '../lib/fetchNotice';
import { isAside, isFinished, newRow, summarise, type FetchRow, type FetchSummary } from '../lib/fetchRows';
import { afterFailure, nextJob, REST_MS, resting } from '../lib/queue';
import { readOwnList, type ListNeed, type ListSite } from '../lib/ownList';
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
  // The person is here to do the site's check for a fic that was set aside: it goes first, and the page comes up.
  doCheck: (key: string) => void;
  // Resolves when the choice is saved; throws a plain sentence when it is not.
  decideNewer: (key: string, which: 'new' | 'mine') => Promise<void>;
  clearFinished: () => void;
  showSite: () => void;
  // Gets a missing summary from FF.net, after any fics that are waiting. Resolves to false when the site has none.
  getSummary: (ficId: number, storyUrl: string) => Promise<boolean>;
  // The button on a fic page: checks now, ignoring the times. Resolves to what the check found, or why it stopped.
  checkNow: (ficId: number) => Promise<CheckRun>;
  // Fics from the wanted list that the PDF stood in for this session, for the sheet's line about them.
  pdfsUsed: number;
  // Looks for the next wanted fic when nothing is running, and sets the failed ones waiting again.
  refreshWanted: () => void;
  retryWanted: () => void;
  // The link of a gone fic on the other site. ficId: the fic the copy belongs to. goneKey: the entry it replaces.
  getElsewhere: (url: string, from: { ficId?: number; goneKey?: string }) => Promise<void>;
  // The person's bookmarks and favourites, as far as they were read since the app started.
  lists: Record<ListSite, OwnList>;
  // Reads the list. It goes before the fics that are being fetched. goOn: from where it stopped.
  readList: (site: ListSite, goOn?: boolean) => void;
  stopList: (site: ListSite) => void;
  // Puts fics from the list in the queue.
  addListed: (site: ListSite, fics: ListedFic[]) => Promise<void>;
  // Takes a row out of the list when it is not being fetched now (the wanted list's Remove).
  forget: (key: string) => void;
  // Makes fics from these PDFs of the wanted list, one after another. It goes on when the sheet closes.
  usePdfs: (keys: string[]) => void;
  pdfUse: PdfUse;
  // Stops asking the site for this fic and makes it from the PDF the person added.
  usePdfNow: (key: string) => Promise<void>;
}

// How the PDFs being made into fics are doing: the keys still to do, the number made this session, and what went
// wrong, by key.
export interface PdfUse {
  left: string[];
  made: number;
  problems: Record<string, string>;
}

export interface OwnList {
  status: 'idle' | 'waiting' | 'reading' | 'done' | 'stopped';
  need: ListNeed | null;
  items: ListedFic[];
  total: number | null;
  others: number;
  // Why it stopped, and where it can go on from.
  reason: string | null;
  next: string | null;
  // The keys that were put in the queue.
  added: ReadonlySet<string>;
}
const NO_LIST: OwnList = { status: 'idle', need: null, items: [], total: null, others: 0, reason: null, next: null, added: new Set() };

interface CheckJob {
  due: DueCheck;
  manual: boolean;
  done: (r: CheckRun) => void;
  failed: (e: unknown) => void;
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
  const triesRef = useRef(new Map<string, number>());
  const checks = useRef<CheckJob[]>([]);
  const [lists, setLists] = useState<Record<ListSite, OwnList>>({ ao3: NO_LIST, ffnet: NO_LIST });
  const listsRef = useRef(lists);
  const setList = useCallback((site: ListSite, fn: (l: OwnList) => OwnList) => {
    listsRef.current = { ...listsRef.current, [site]: fn(listsRef.current[site]) };
    setLists(listsRef.current);
  }, []);
  // The fic that made way for a list. It waits again, and goes on from the chapters it has.
  const madeWay = useRef<string | null>(null);
  // Between two fics from the checks the site rests 20 to 40 seconds; the person's own fics never wait.
  const nextCheckAt = useRef(0);
  const restUntil = useRef<Partial<Record<'ao3' | 'ffnet', number>>>({});
  const polling = useRef(false);
  // The wanted list was asked and has no fic without a row, for the sites that are not resting.
  const wantedDry = useRef(false);
  // Fics in a row, per site, that met its human check.
  // The person opened the site window themselves, so it is put away for them when its page is done.
  const siteShown = useRef(false);
  const checksMet = useRef<Partial<Record<'ao3' | 'ffnet', number>>>({});
  const [more, setMore] = useState(false);
  const [pdfsUsed, setPdfsUsed] = useState(0);
  const pdfLeft = useRef<string[]>([]);
  const [pdfUse, setPdfUse] = useState<PdfUse>({ left: [], made: 0, problems: {} });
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
      // A fic that is in the library, or added now, is off the wanted list.
      if (o && (o.kind === 'added' || o.kind === 'already_here' || o.kind === 'newer_copy')) void api.wantedDone(key).catch(() => {});
      // Anything else must also leave its place, or the ones behind it would wait for ever.
      else void api.wantedFailed(key, o?.kind === 'failed' ? o.reason : 'It could not be added.', false).catch(() => {});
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
          case 'pdf_queued':
          case 'pdf_here':
          case 'pdf_no_link':
            return { ...r, state: { status: 'failed', reason: 'This is a PDF, not a fic link.' } };
          case 'failed':
            return { ...r, state: { status: 'failed', reason: o.reason } };
        }
      });
    },
    [patch],
  );

  // Starts the next job, if none is running: the person's fics, then summaries, then checks (see lib/queue.ts).
  const pump = useCallback(() => {
    if (busy.current) return;
    // The person waits in front of their list, so it goes first.
    const listed = (['ao3', 'ffnet'] as const).find((s) => listsRef.current[s].status === 'waiting');
    if (listed) {
      busy.current = true;
      madeWay.current = null;
      const abort = new AbortController();
      current.current = { key: `list-${listed}`, abort };
      setList(listed, (l) => ({ ...l, status: 'reading', reason: null }));
      void readOwnList(listed, listsRef.current[listed].next, abort.signal, {
        site: api.site,
        readPage: api.readList,
        pace,
        // The browser mock has no site to be careful with.
        gapMs: pace.pollMs < REAL_PACE.pollMs ? 400 : 8000,
        need: (need) => setList(listed, (l) => ({ ...l, need })),
        page: (view) =>
          setList(listed, (l) => {
            const have = new Set(l.items.map((x) => x.key));
            return { ...l, items: [...l.items, ...view.items.filter((x) => !have.has(x.key))], total: view.total ?? l.total, others: l.others + view.others };
          }),
      })
        .then((end) =>
          setList(listed, (l) => (end.end === 'done' ? { ...l, status: 'done', need: null, next: null } : { ...l, status: 'stopped', need: null, reason: end.reason, next: end.next })),
        )
        .finally(() => {
          current.current = null;
          busy.current = false;
          pumpRef.current();
        });
      return;
    }
    const now = Date.now();
    const waitingRows = rowsRef.current.filter((r) => r.state.status === 'waiting');
    // Nobody waits for an automatic summary, so it does not disturb a site that rests.
    const canLook = (j: SummaryJob) => j.asked || !resting(restUntil.current, 'ffnet', now);
    const summariesReady = summaries.current.filter(canLook).length;
    const decision = nextJob({
      rows: waitingRows.map((r) => ({ site: r.site, aside: isAside(r) })),
      moreWanted: !wantedDry.current,
      summaries: summariesReady,
      summariesResting: summaries.current.length - summariesReady,
      checks: checks.current.map((c) => ({ site: c.due.site, manual: c.manual, ficId: c.due.fic_id })),
      now,
      nextCheckAt: nextCheckAt.current,
      hidden: isAndroid() && document.visibilityState === 'hidden',
      restUntil: restUntil.current,
    });
    if (decision.kind === 'ask') {
      refreshWantedRef.current();
      return;
    }
    if (decision.kind === 'wait') {
      window.setTimeout(() => {
        // A site that was passed over may be back.
        wantedDry.current = false;
        pumpRef.current();
      }, Math.max(decision.ms, 50));
      return;
    }
    const next = decision.kind === 'row' ? rowsRef.current.find((r) => r.key === waitingRows[decision.index]?.key) : undefined;
    const job = decision.kind === 'summary' ? summaries.current.splice(summaries.current.findIndex(canLook), 1)[0] : undefined;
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
      if (decision.kind === 'check') {
        const check = checks.current.splice(decision.index, 1)[0];
        busy.current = true;
        const abort = new AbortController();
        current.current = { key: `check-${check.due.fic_id}`, abort };
        const deps: CheckDeps = {
          begin: api.fetchBegin,
          page: api.fetchPage,
          drop: api.fetchDrop,
          site: api.site,
          pace,
          report: () => {},
          // A fic the person added waits for the page in hand to finish, then the check pauses.
          yieldNow: () => rowsRef.current.some((r) => r.state.status === 'waiting'),
          checkPage: api.checkPage,
          checkFailed: api.checkFailed,
        };
        void runCheck(check.due, abort.signal, deps)
          .then((r) => {
            if ('paused' in r) {
              // Back to the front of the checks, from the page that was next.
              checks.current.unshift({ ...check, due: { ...check.due, url: r.paused.url } });
              return;
            }
            if ('failed' in r && (r.failed === 'blocked' || r.failed === 'check')) {
              restUntil.current[check.due.site] = Date.now() + REST_MS;
            }
            check.done(r);
          })
          .catch(check.failed)
          .finally(() => {
            current.current = null;
            busy.current = false;
            if (!check.manual) nextCheckAt.current = Date.now() + gapAfterCheck(Math.random());
            pumpRef.current();
          });
        return;
      }
      siteShown.current = false;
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
      site: {
        ...api.site,
        show: async (front) => {
          if (front && !next.mine) return;
          if (!front) siteShown.current = false;
          await api.site.show(front);
        },
      },
      siteShown: () => siteShown.current,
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
        triesRef.current.clear();
        checksMet.current[next.site] = 0;
        void start([end.path], (outcomes) => onOutcome(key, outcomes));
      } else if (end.end === 'failed') {
        const tries = (triesRef.current.get(key) ?? 0) + 1;
        triesRef.current.set(key, tries);
        const gone = end.reason === GONE;
        const needed = end.needed === true;
        const met = needed ? (checksMet.current[next.site] ?? 0) + 1 : 0;
        if (needed) checksMet.current[next.site] = met;
        const again = afterFailure({ gone, blocked: end.blocked, needed, timedOut: end.reason === TOO_LONG }, tries, met);
        if (again) {
          restUntil.current[next.site] = Date.now() + again.rest;
          // Behind all the others. The person has had their chance at it, so it no longer comes to the front by itself.
          write([
            ...rowsRef.current.filter((r) => r.key !== key),
            ...rowsRef.current.filter((r) => r.key === key).map((r): FetchRow => ({ ...r, mine: false, state: { status: 'waiting', why: again.why, check: again.check } })),
          ]);
          return;
        }
        patch(key, (r) => ({ ...r, state: { status: 'failed', reason: end.reason, gone } }));
        // A fic gone from the site turns its PDF into the fic; the wanted list is told either way.
        await api
          .wantedFailed(key, end.reason, gone)
          .then((r) => {
            const made = r.usedPdf;
            if (made === null) return;
            setPdfsUsed((n) => n + 1);
            patch(key, (x) => (x.state.status === 'failed' ? { ...x, state: { ...x.state, pdfFic: made } } : x));
          })
          .catch(() => {});
      } else if (madeWay.current === key) {
        madeWay.current = null;
        patch(key, (r) => ({ ...r, state: { status: 'waiting' } }));
      } else {
        patch(key, (r) => (r.state.status === 'cancelled' || r.state.status === 'adding' ? r : { ...r, state: { status: 'cancelled' } }));
        // Out of the way of the next one, and still in the list to try again.
        await api.wantedFailed(key, 'Cancelled.', false).catch(() => {});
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
  }, [pace, patch, write, start, onOutcome, setList]);

  // The finally block calls the latest pump, so a chain of fics never calls a stale one.
  const pumpRef = useRef(pump);
  pumpRef.current = pump;

  // Asks for the next wanted fic when no other is ready, and gives it a row. The Rust half keeps the order.
  const refreshWanted = useCallback(() => {
    if (polling.current || busy.current) return;
    const now = Date.now();
    if (rowsRef.current.some((r) => r.state.status === 'waiting' && !isAside(r) && !resting(restUntil.current, r.site, now))) return;
    polling.current = true;
    void api
      .wantedNext(
        rowsRef.current.map((r) => r.key),
        (['ao3', 'ffnet'] as const).filter((s) => resting(restUntil.current, s, now)),
      )
      .then(async (w) => {
        const usable = w && w.url && (w.site === 'ao3' || w.site === 'ffnet') && !rowsRef.current.some((r) => r.key === w.key);
        if (!usable) {
          wantedDry.current = true;
          // What is left behind a rest still counts as part of the batch.
          const have = new Set(rowsRef.current.map((r) => r.key));
          const list = await api.wantedList();
          setMore(list.some((x) => x.state === 'waiting' && !have.has(x.key)));
          return;
        }
        if (!w.url || (w.site !== 'ao3' && w.site !== 'ffnet')) return;
        setMore(true);
        write([...rowsRef.current, { key: w.key, site: w.site, url: w.url, decided: null, state: { status: 'waiting' } }]);
      })
      .catch(() => {
        wantedDry.current = true;
      })
      .finally(() => {
        polling.current = false;
        pumpRef.current();
      });
  }, [write]);
  const refreshWantedRef = useRef(refreshWanted);
  refreshWantedRef.current = refreshWanted;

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

  const doCheck = useCallback(
    (key: string) => {
      const row = rowsRef.current.find((r) => r.key === key);
      if (!row || row.state.status !== 'waiting') return;
      delete restUntil.current[row.site];
      checksMet.current[row.site] = 0;
      wantedDry.current = false;
      write([{ ...row, mine: true, state: { status: 'waiting' } }, ...rowsRef.current.filter((r) => r.key !== key)]);
      pumpRef.current();
    },
    [write],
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
    siteShown.current = true;
    void api.site.show(true).catch(() => {});
  }, []);

  const getSummary = useCallback((ficId: number, storyUrl: string) => {
    return new Promise<boolean>((done, failed) => {
      summaries.current.push({ ficId, url: storyUrl, asked: true, done, failed });
      pumpRef.current();
    });
  }, []);

  const checkNow = useCallback((ficId: number) => {
    return new Promise<CheckRun>((done, failed) => {
      void api
        .checkNow(ficId)
        .then((due) => {
          checks.current.unshift({ due, manual: true, done, failed });
          pumpRef.current();
        })
        .catch(failed);
    });
  }, []);

  // Asks the Rust half what is due, but only when nothing else is running: the person's fics go first.
  const scheduleDue = useCallback(async () => {
    if (busy.current || rowsRef.current.some((r) => r.state.status === 'waiting')) return;
    try {
      const paired = isAndroid() ? (await api.syncState()).peers.length > 0 : false;
      const due = await api.checksDue(paired);
      const queued = new Set(checks.current.map((c) => c.due.fic_id));
      for (const d of due) {
        if (queued.has(d.fic_id)) continue;
        checks.current.push({ due: d, manual: false, done: () => {}, failed: () => {} });
      }
      pumpRef.current();
    } catch {
      // A check that cannot be asked for is tried at the next time.
    }
  }, []);
  const scheduleDueRef = useRef(scheduleDue);
  scheduleDueRef.current = scheduleDue;

  const retryWanted = useCallback(() => {
    void api
      .wantedRetry()
      .then(() => {
        write(rowsRef.current.map((r) => (r.state.status === 'failed' && r.url ? { ...r, state: { status: 'waiting' } } : r)));
        pumpRef.current();
      })
      .catch(() => {});
  }, [write]);

  const forget = useCallback(
    (key: string) => {
      write(rowsRef.current.filter((r) => r.key !== key || r.state.status === 'working' || r.state.status === 'adding'));
      void api.wantedRemove(key).catch(() => {});
    },
    [write],
  );

  const getElsewhere = useCallback(
    async (url: string, from: { ficId?: number; goneKey?: string }) => {
      const [link] = await api.parseLinks(url);
      if (!link) throw new Error(NO_LINK);
      if (from.ficId !== undefined) await api.foundElsewhere(from.ficId, url);
      const { added } = await addLinks(url);
      // A link that was tried before has its row already.
      if (added === 0) retry(link.key);
      if (from.goneKey !== undefined && from.goneKey !== link.key) forget(from.goneKey);
    },
    [addLinks, retry, forget],
  );

  const readList = useCallback(
    (site: ListSite, goOn = false) => {
      if (listsRef.current[site].status === 'waiting' || listsRef.current[site].status === 'reading') return;
      setList(site, (l) => (goOn ? { ...l, status: 'waiting' } : { ...NO_LIST, status: 'waiting', added: l.added }));
      const row = rowsRef.current.find((r) => r.key === current.current?.key);
      if (row && (row.state.status === 'working' || row.state.status === 'needs_you')) {
        madeWay.current = row.key;
        current.current?.abort.abort();
      }
      pumpRef.current();
    },
    [setList],
  );

  const stopList = useCallback(
    (site: ListSite) => {
      if (current.current?.key === `list-${site}`) current.current.abort.abort();
      else setList(site, (l) => (l.status === 'waiting' ? { ...l, status: 'stopped' } : l));
    },
    [setList],
  );

  const addListed = useCallback(
    async (site: ListSite, fics: ListedFic[]) => {
      await api.wantedAdd(fics.map(({ url, title }) => ({ url, title })));
      setList(site, (l) => ({ ...l, added: new Set([...l.added, ...fics.map((f) => f.key)]) }));
    },
    [setList],
  );

  const usePdfs = useCallback((keys: string[]) => {
    const idle = pdfLeft.current.length === 0;
    const fresh = keys.filter((k) => !pdfLeft.current.includes(k));
    if (fresh.length === 0) return;
    pdfLeft.current = [...pdfLeft.current, ...fresh];
    setPdfUse((u) => ({
      ...u,
      left: pdfLeft.current,
      problems: Object.fromEntries(Object.entries(u.problems).filter(([k]) => !fresh.includes(k))),
    }));
    if (!idle) return;
    void (async () => {
      for (let key = pdfLeft.current[0]; key !== undefined; key = pdfLeft.current[0]) {
        const at = key;
        let problem: string | null = null;
        try {
          await api.wantedUsePdf(at);
        } catch (e) {
          problem = errorText(e, 'The PDF could not be used. Try again.');
        }
        pdfLeft.current = pdfLeft.current.filter((k) => k !== at);
        setPdfUse((u) => ({
          left: pdfLeft.current,
          made: problem === null ? u.made + 1 : u.made,
          problems: problem === null ? u.problems : { ...u.problems, [at]: problem },
        }));
      }
    })();
  }, []);

  const usePdfNow = useCallback(
    async (key: string) => {
      // 'adding' first: the stopped fetch then leaves the row alone.
      patch(key, (r) => ({ ...r, state: { status: 'adding' } }));
      if (current.current?.key === key) current.current.abort.abort();
      try {
        const id = await api.wantedUsePdf(key);
        const f = await api.getFic(id).catch(() => null);
        if (f) patch(key, (r) => ({ ...r, state: { status: 'added', fic_id: id, title: f.title, cut: f.cut_count, review: f.review_count } }));
        else write(rowsRef.current.filter((r) => r.key !== key));
      } catch (e) {
        patch(key, (r) => ({ ...r, state: { status: 'failed', reason: errorText(e, 'The PDF could not be used. Try again.') } }));
      }
    },
    [patch, write],
  );

  // Times for the checks: 20 seconds after start, when the Rust half ticks (every 10 minutes and after a sync), when
  // a sync changes, and every 10 minutes while the window is in view.
  useEffect(() => {
    const first = window.setTimeout(() => void scheduleDueRef.current(), 20_000);
    const every = window.setInterval(() => {
      if (document.visibilityState === 'visible') void scheduleDueRef.current();
    }, 10 * 60_000);
    const onVisible = () => {
      if (document.visibilityState === 'visible') pumpRef.current();
    };
    document.addEventListener('visibilitychange', onVisible);
    let offTick: (() => void) | null = null;
    let offSync: (() => void) | null = null;
    let offWanted: (() => void) | null = null;
    let disposed = false;
    void api.onChecksTick(() => void scheduleDueRef.current()).then((u) => (disposed ? u() : (offTick = u)));
    void api.onSyncChanged(() => void scheduleDueRef.current()).then((u) => (disposed ? u() : (offSync = u)));
    void api.onWantedChanged(() => {
      wantedDry.current = false;
      refreshWantedRef.current();
    }).then((u) => (disposed ? u() : (offWanted = u)));
    refreshWantedRef.current();
    return () => {
      disposed = true;
      window.clearTimeout(first);
      window.clearInterval(every);
      document.removeEventListener('visibilitychange', onVisible);
      offTick?.();
      offSync?.();
      offWanted?.();
    };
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
      doCheck,
      decideNewer,
      clearFinished,
      showSite,
      getSummary,
      checkNow,
      pdfsUsed,
      refreshWanted,
      retryWanted,
      forget,
      usePdfs,
      pdfUse,
      usePdfNow,
      getElsewhere,
      lists,
      readList,
      stopList,
      addListed,
    }),
    [rows, addLinks, cancel, cancelAll, retry, checkForNewer, doCheck, decideNewer, clearFinished, showSite, getSummary, checkNow, pdfsUsed, refreshWanted, retryWanted, forget, usePdfs, pdfUse, usePdfNow, getElsewhere, lists, readList, stopList, addListed],
  );

  return <FetchCtx.Provider value={value}>{children}</FetchCtx.Provider>;
}

export function useFetch(): FetchState {
  const ctx = useContext(FetchCtx);
  if (!ctx) throw new Error('useFetch must be used inside FetchProvider');
  return ctx;
}
