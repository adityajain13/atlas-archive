import { useMemo, useRef, useState } from 'react';
import { api, fetchPace } from '../../api';
import type { ImportOutcome, LinkView } from '../../api/types';
import { gapAfterCheck, runCheck, type CheckRun } from '../../lib/checks';
import { errorText } from '../../lib/errors';
import { fetchFic, fetchSummary, GONE, TOO_LONG, type FetchDeps, type FicEnd } from '../../lib/fetcher';
import { isAside, isFinished, newRow, shortAddress, type FetchRow } from '../../lib/fetchRows';
import { listSite, type ListKey } from '../../lib/ownList';
import { isAndroid } from '../../lib/platform';
import { seriesIn } from '../../lib/series';
import { afterFailure, nextJob, REST_MS, resting, SHORT_REST_MS, type Site } from '../../lib/queue';
import type { useImport } from '../ImportContext';
import { rowAfterImport } from './outcome';
import { NO_LINK, type AddResult, type CheckJob, type SummaryJob } from './types';
import type { useOwnLists } from './useOwnLists';

type RowState = FetchRow['state'];
type Status = RowState['status'];

const isSite = (s: string | null): s is Site => s === 'ao3' || s === 'ffnet';

// The queue of everything that needs the site window. One job runs at a time: a list of the person's own, their fics,
// then summaries, then checks (lib/queue.ts has the order). Its functions are made once and read the newest values.
export function useQueue(start: ReturnType<typeof useImport>['start'], own: ReturnType<typeof useOwnLists>) {
  const [rows, setRows] = useState<FetchRow[]>([]);
  // Wanted fics that have no row yet.
  const [more, setMore] = useState(false);
  // Fics that were made from their PDF, as the site did not have them any more.
  const [pdfsUsed, setPdfsUsed] = useState(0);
  const newest = useRef({ start, own });
  newest.current = { start, own };

  const queue = useMemo(() => {
    const pace = fetchPace();
    let all: FetchRow[] = [];
    let current: { key: string; abort: AbortController } | null = null;
    let busy = false;
    const summaries: SummaryJob[] = [];
    const checks: CheckJob[] = [];
    // How often a fic failed since another came in, and the fics in a row, per site, that met its human check.
    const tries = new Map<string, number>();
    const checksMet: Partial<Record<Site, number>> = {};
    // Between two fics from the checks the site rests 20 to 40 seconds; the person's own fics never wait.
    let nextCheckAt = 0;
    const restUntil: Partial<Record<Site, number>> = {};
    // The wanted list is being asked, and it has no fic without a row, for the sites that are not resting.
    let asking = false;
    let wantedDry = false;
    // The fic that made way for a list. It waits again, and goes on from the chapters it has.
    let madeWay: string | null = null;
    // The person opened the site window themselves, so it is put away for them when its page is done.
    let siteShown = false;

    const write = (next: FetchRow[]) => {
      all = next;
      setRows(next);
    };
    const patch = (key: string, fn: (r: FetchRow) => FetchRow) => write(all.map((r) => (r.key === key ? fn(r) : r)));
    const setState = (key: string, state: RowState) => patch(key, (r) => ({ ...r, state }));
    // Only a row in one of these states goes on to wait.
    const waitAgain = (key: string, from: Status[]) => {
      patch(key, (r) => (from.includes(r.state.status) ? { ...r, state: { status: 'waiting' } } : r));
      pump();
    };
    const rowOf = (key: string) => all.find((r) => r.key === key);

    // Runs one job. The next begins when it is over, however it ended.
    const occupy = (key: string, work: (signal: AbortSignal) => Promise<void>) => {
      busy = true;
      const abort = new AbortController();
      current = { key, abort };
      void work(abort.signal).finally(() => {
        current = null;
        busy = false;
        pump();
      });
    };

    const pump = () => {
      if (busy) return;
      // The person waits in front of their list, so it goes first.
      const site = newest.current.own.waiting();
      if (site) {
        madeWay = null;
        occupy(`list-${site}`, async (signal) => {
          await newest.current.own.read(site, signal);
          if (signal.aborted) return;
          // The fics come from the same site, so they rest with the list.
          const l = newest.current.own.now(site);
          if (l.status === 'stopped' && /slow down/.test(l.reason ?? '')) restUntil[listSite(site)] = Date.now() + REST_MS;
          goOnLater(site);
        });
        return;
      }
      const now = Date.now();
      const waiting = all.filter((r) => r.state.status === 'waiting');
      // Nobody waits for an automatic summary, so it does not disturb a site that rests.
      const canLook = (j: SummaryJob) => j.asked || !resting(restUntil, 'ffnet', now);
      const ready = summaries.filter(canLook).length;
      const next = nextJob({
        rows: waiting.map((r) => ({ site: r.site, aside: isAside(r) })),
        moreWanted: !wantedDry,
        summaries: ready,
        summariesResting: summaries.length - ready,
        checks: checks.map((c) => ({ site: c.due.site, manual: c.manual, ficId: c.due.fic_id })),
        now,
        nextCheckAt,
        hidden: isAndroid() && document.visibilityState === 'hidden',
        restUntil,
      });
      switch (next.kind) {
        case 'row':
          return runRow(waiting[next.index]);
        case 'ask':
          return askWanted();
        case 'summary':
          return runSummary(summaries.splice(summaries.findIndex(canLook), 1)[0]);
        case 'check':
          return runDue(checks.splice(next.index, 1)[0]);
        case 'wait':
          window.setTimeout(() => {
            // A site that was passed over may be back.
            wantedDry = false;
            pump();
          }, Math.max(next.ms, 50));
          return;
        case 'idle':
          siteShown = false;
          void api.site.close().catch(() => {});
      }
    };

    const runSummary = (job: SummaryJob) =>
      occupy(`summary-${job.ficId}`, (signal) =>
        fetchSummary(job.url, signal, { site: api.site, pace, readSummary: api.readSummary, asked: job.asked })
          .then(async (summary) => {
            if (summary) await api.updateFic(job.ficId, { summary });
            job.done(summary !== null);
          })
          .catch(job.failed),
      );

    const runDue = (check: CheckJob) =>
      occupy(`check-${check.due.fic_id}`, (signal) =>
        runCheck(check.due, signal, {
          begin: api.fetchBegin,
          page: api.fetchPage,
          drop: api.fetchDrop,
          site: api.site,
          pace,
          report: () => {},
          // A fic the person added waits for the page in hand to finish, then the check pauses.
          yieldNow: () => all.some((r) => r.state.status === 'waiting'),
          checkPage: api.checkPage,
          checkFailed: api.checkFailed,
        })
          .then((r) => {
            if ('paused' in r) {
              // Back to the front of the checks, from the page that was next.
              checks.unshift({ ...check, due: { ...check.due, url: r.paused.url } });
              return;
            }
            if ('failed' in r && (r.failed === 'blocked' || r.failed === 'check')) restUntil[check.due.site] = Date.now() + REST_MS;
            if ('cancelled' in r && !check.manual) checks.push(check);
            check.done(r);
          })
          .catch(check.failed)
          .finally(() => {
            if (!check.manual) nextCheckAt = Date.now() + gapAfterCheck(Math.random());
          }),
      );

    const runRow = (row: FetchRow) => {
      const { key } = row;
      const deps: FetchDeps = {
        begin: api.fetchBegin,
        page: api.fetchPage,
        drop: api.fetchDrop,
        site: {
          ...api.site,
          show: async (front) => {
            if (front && !row.mine) return;
            if (!front) siteShown = false;
            await api.site.show(front);
          },
        },
        siteShown: () => siteShown,
        pace,
        report: (u) => setState(key, u.state === 'needs_you' ? { status: 'needs_you' } : { status: 'working', done: u.done, total: u.total, title: u.title }),
      };
      occupy(key, async (signal) => {
        try {
          setState(key, { status: 'working', done: 0, total: null, title: null });
          const end = await fetchFic({ key, site: row.site, url: row.url }, signal, deps);
          // From here a Cancel has nothing to stop.
          current = null;
          await afterFetch(row, end);
        } catch (e) {
          setState(key, { status: 'failed', reason: errorText(e, 'The fic could not be fetched. Try again.') });
        }
      });
    };

    const afterFetch = async (row: FetchRow, end: FicEnd) => {
      const { key, site } = row;
      if (end.end === 'finished') {
        setState(key, { status: 'adding' });
        tries.clear();
        checksMet[site] = 0;
        void newest.current.start([end.path], (outcomes) => onImported(key, outcomes[0]));
        return;
      }
      if (end.end === 'cancelled') {
        if (madeWay === key) {
          madeWay = null;
          setState(key, { status: 'waiting' });
          return;
        }
        patch(key, (r) => (r.state.status === 'cancelled' || r.state.status === 'adding' ? r : { ...r, state: { status: 'cancelled' } }));
        // Out of the way of the next one, and still in the list to try again.
        await api.wantedFailed(key, 'Cancelled.', false).catch(() => {});
        return;
      }
      const tried = (tries.get(key) ?? 0) + 1;
      tries.set(key, tried);
      const gone = end.reason === GONE;
      const needed = end.needed === true;
      const met = needed ? (checksMet[site] ?? 0) + 1 : 0;
      if (needed) checksMet[site] = met;
      const again = afterFailure({ gone, blocked: end.blocked, needed, timedOut: end.reason === TOO_LONG }, tried, met);
      if (again) {
        restUntil[site] = Date.now() + again.rest;
        // Behind all the others. The person has had their chance at it, so it no longer comes to the front by itself.
        write([
          ...all.filter((r) => r.key !== key),
          ...all.filter((r) => r.key === key).map((r): FetchRow => ({ ...r, mine: false, state: { status: 'waiting', why: again.why, check: again.check } })),
        ]);
        return;
      }
      setState(key, { status: 'failed', reason: end.reason, gone });
      // A fic gone from the site turns its PDF into the fic; the wanted list is told either way.
      const made = await api.wantedFailed(key, end.reason, gone).then(
        (r) => r.usedPdf,
        () => null,
      );
      if (made === null) return;
      setPdfsUsed((n) => n + 1);
      patch(key, (r) => (r.state.status === 'failed' ? { ...r, state: { ...r.state, pdfFic: made } } : r));
    };

    const onImported = (key: string, o: ImportOutcome | undefined) => {
      if (o?.kind === 'added' && key.startsWith('ffnet-')) {
        const url = rowOf(key)?.url;
        // The phone page has no summary, so it is looked up once the fic is safe in the library.
        void api
          .getFic(o.fic_id)
          .then((fic) => {
            if (fic.summary || !url) return;
            summaries.push({ ficId: o.fic_id, url, asked: false, done: () => {}, failed: () => {} });
            pump();
          })
          .catch(() => {});
      }
      // A fic that is in the library, or added now, is off the wanted list.
      if (o && (o.kind === 'added' || o.kind === 'already_here' || o.kind === 'newer_copy')) void api.wantedDone(key).catch(() => {});
      // Anything else must also leave its place, or the ones behind it would wait for ever.
      else void api.wantedFailed(key, o?.kind === 'failed' ? o.reason : 'It could not be added.', false).catch(() => {});
      patch(key, (r) => rowAfterImport(r, o));
    };

    // Asks for the next wanted fic when no other is ready, and gives it a row. The Rust half keeps the order.
    const askWanted = () => {
      if (asking || busy) return;
      const now = Date.now();
      if (all.some((r) => r.state.status === 'waiting' && !isAside(r) && !resting(restUntil, r.site, now))) return;
      asking = true;
      void api
        .wantedNext(
          all.map((r) => r.key),
          (['ao3', 'ffnet'] as const).filter((s) => resting(restUntil, s, now)),
        )
        .then(async (w) => {
          if (w?.url && isSite(w.site) && !rowOf(w.key)) {
            setMore(true);
            write([...all, { key: w.key, site: w.site, url: w.url, decided: null, state: { status: 'waiting' } }]);
            return;
          }
          wantedDry = true;
          // What is left behind a rest still counts as part of the batch.
          const list = await api.wantedList();
          setMore(list.some((x) => x.state === 'waiting' && !rowOf(x.key)));
        })
        .catch(() => {
          wantedDry = true;
        })
        .finally(() => {
          asking = false;
          pump();
        });
    };

    const addLinks = async (text: string, read = false): Promise<AddResult> => {
      const lines = text
        .split(/\r?\n/)
        .map((l) => l.trim())
        .filter(Boolean);
      const views: LinkView[] = await api.parseLinks(text);
      const series = seriesIn(text);
      if (views.length === 0 && series.length === 0) throw new Error(NO_LINK);
      if (read)
        await api.wantedAdd(
          views.map((v) => ({ url: v.url, title: shortAddress(v) })),
          true,
        );
      const perLine = await Promise.all(lines.map((l) => api.parseLinks(l)));
      const skipped = perLine.filter((found, i) => found.length === 0 && seriesIn(lines[i]).length === 0).length;
      const fresh = views.filter((v) => !rowOf(v.key));
      if (fresh.length > 0) write([...all, ...fresh.map(newRow)]);
      pump();
      return { added: fresh.length, duplicates: views.length - fresh.length, skipped, series };
    };

    const cancel = (key: string) => {
      if (current?.key === key) current.abort.abort();
      else patch(key, (r) => (r.state.status === 'waiting' ? { ...r, state: { status: 'cancelled' } } : r));
    };
    const cancelCurrent = () => current?.abort.abort();
    const cancelAll = () => {
      cancelCurrent();
      write(all.map((r) => (r.state.status === 'waiting' ? { ...r, state: { status: 'cancelled' } } : r)));
    };
    const retry = (key: string) => waitAgain(key, ['failed', 'cancelled']);
    const checkForNewer = (key: string) => waitAgain(key, ['already']);

    const doCheck = (key: string) => {
      const row = rowOf(key);
      if (!row || row.state.status !== 'waiting') return;
      delete restUntil[row.site];
      checksMet[row.site] = 0;
      wantedDry = false;
      write([{ ...row, mine: true, state: { status: 'waiting' } }, ...all.filter((r) => r.key !== key)]);
      pump();
    };

    const decideNewer = async (key: string, which: 'new' | 'mine') => {
      const row = rowOf(key);
      if (row?.state.status !== 'newer') return;
      const { token } = row.state;
      if (which === 'new') await api.useNewerCopy(token);
      else await api.discardNewerCopy(token);
      patch(key, (r) => ({ ...r, decided: which }));
    };

    const clearFinished = () => write(all.filter((r) => !isFinished(r)));
    const forget = (key: string) => {
      write(all.filter((r) => r.key !== key || r.state.status === 'working' || r.state.status === 'adding'));
      void api.wantedRemove(key).catch(() => {});
    };
    const showSite = () => {
      siteShown = true;
      void api.site.show(true).catch(() => {});
    };

    const getSummary = (ficId: number, url: string) =>
      new Promise<boolean>((done, failed) => {
        summaries.push({ ficId, url, asked: true, done, failed });
        pump();
      });
    const checkNow = async (ficId: number) => {
      const due = await api.checkNow(ficId);
      return new Promise<CheckRun>((done, failed) => {
        checks.unshift({ due, manual: true, done, failed });
        pump();
      });
    };

    // Asks the Rust half what is due, but only when nothing else is running: the person's fics go first.
    const scheduleDue = async () => {
      if (busy || all.some((r) => r.state.status === 'waiting')) return;
      try {
        const paired = isAndroid() ? (await api.syncState()).peers.length > 0 : false;
        const due = await api.checksDue(paired);
        const queued = new Set(checks.map((c) => c.due.fic_id));
        checks.push(...due.filter((d) => !queued.has(d.fic_id)).map((d) => ({ due: d, manual: false, done: () => {}, failed: () => {} })));
        pump();
      } catch {
        // A check that cannot be asked for is tried at the next time.
      }
    };

    const wantedChanged = () => {
      wantedDry = false;
      askWanted();
    };
    const retryWanted = () => {
      void api
        .wantedRetry()
        .then(() => {
          write(all.map((r) => (r.state.status === 'failed' && r.url ? { ...r, state: { status: 'waiting' } } : r)));
          pump();
        })
        .catch(() => {});
    };

    const getElsewhere = async (url: string, from: { ficId?: number; goneKey?: string }) => {
      const [link] = await api.parseLinks(url);
      if (!link) throw new Error(NO_LINK);
      if (from.ficId !== undefined) await api.foundElsewhere(from.ficId, url);
      const { added } = await addLinks(url);
      // A link that was tried before has its row already.
      if (added === 0) retry(link.key);
      if (from.goneKey !== undefined && from.goneKey !== link.key) forget(from.goneKey);
    };

    const usePdfNow = async (key: string) => {
      // 'adding' first: the stopped fetch then leaves the row alone.
      setState(key, { status: 'adding' });
      if (current?.key === key) current.abort.abort();
      try {
        const id = await api.wantedUsePdf(key);
        const f = await api.getFic(id).catch(() => null);
        if (f) setState(key, { status: 'added', fic_id: id, title: f.title, cut: f.cut_count, review: f.review_count });
        else write(all.filter((r) => r.key !== key));
      } catch (e) {
        setState(key, { status: 'failed', reason: errorText(e, 'The PDF could not be used. Try again.') });
      }
    };

    // A list that is added whole goes on by itself when something stopped it. After an hour, as the site may have asked for
    // that, and no more when it gets nowhere.
    const stuck = new Map<ListKey, { at: string | null; times: number }>();
    const goOnLater = (site: ListKey) => {
      window.setTimeout(() => {
        const l = newest.current.own.now(site);
        if (!l.all || l.status !== 'stopped') return;
        const was = stuck.get(site);
        const times = was?.at === l.next ? was.times + 1 : 1;
        stuck.set(site, { at: l.next, times });
        if (times > 5) return;
        window.setTimeout(() => {
          const still = newest.current.own.now(site);
          if (still.all && still.status === 'stopped') readList(site, true);
        }, times === 1 && !/slow down/.test(l.reason ?? '') ? SHORT_REST_MS : REST_MS);
      }, 0);
    };
    const addAll = async (site: ListKey, read: boolean) => {
      await newest.current.own.addAll(site, read);
      const { status } = newest.current.own.now(site);
      if (status === 'idle' || status === 'stopped') readList(site, status === 'stopped');
    };
    const readList = (site: ListKey, goOn = false) => {
      if (!newest.current.own.ask(site, goOn)) return;
      const row = current && rowOf(current.key);
      if (row && (row.state.status === 'working' || row.state.status === 'needs_you')) {
        madeWay = row.key;
        cancelCurrent();
      } else if (current && !row && !current.key.startsWith('list-')) {
        // A check of a fic or the look for a summary is done by itself, so it waits for the person, not the other way round.
        cancelCurrent();
      }
      pump();
    };
    const stopList = (site: ListKey) => {
      // Stopped by the person: it does not start again by itself.
      if (newest.current.own.now(site).all) newest.current.own.stopAll(site);
      if (current?.key === `list-${site}`) cancelCurrent();
      else newest.current.own.giveUp(site);
    };
    // The lists that were being added whole when the app was closed.
    const resumeLists = () => {
      for (const site of newest.current.own.whole()) readList(site, true);
    };

    return {
      addAll,
      addLinks,
      askWanted,
      cancel,
      cancelAll,
      cancelCurrent,
      checkForNewer,
      checkNow,
      clearFinished,
      decideNewer,
      doCheck,
      forget,
      getElsewhere,
      getSummary,
      pump,
      readList,
      resumeLists,
      retry,
      retryWanted,
      scheduleDue,
      showSite,
      stopList,
      usePdfNow,
      wantedChanged,
    };
  }, []);

  return { rows, more, pdfsUsed, queue };
}
