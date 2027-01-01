import type { SiteWindow } from '../api/backend';
import type { FetchStep, SiteRead, SummaryFound } from '../api/types';
import { errorText } from './errors';

// One fic, one page at a time. This is plain code with no React: the context gives it the backend and the site window,
// and it reports what the rows should show.

// How fast the page side checks and gives up. The real app keeps the site's pace; the browser mock runs faster.
export interface Pace {
  pollMs: number;
  // A check, login or other page that stays for this long needs the person.
  needsAfterMs: number;
  // No fic page within this long (not counting time the person is needed).
  waitLimitMs: number;
  // Time the person may take on a check before the fic gives up.
  neededLimitMs: number;
  // Used for the time left on FF.net, where each chapter waits about this long.
  secondsPerChapter: number;
}

export const REAL_PACE: Pace = {
  pollMs: 500,
  needsAfterMs: 4000,
  waitLimitMs: 60_000,
  neededLimitMs: 10 * 60_000,
  secondsPerChapter: 7,
};

export const FAST_PACE: Pace = {
  pollMs: 250,
  needsAfterMs: 1000,
  waitLimitMs: 60_000,
  neededLimitMs: 10 * 60_000,
  secondsPerChapter: 7,
};

export interface FetchDeps {
  begin(url: string): Promise<FetchStep>;
  page(key: string, pageUrl: string, html: string): Promise<FetchStep>;
  drop(key: string): Promise<void>;
  site: Pick<SiteWindow, 'open' | 'read' | 'show'> & Partial<Pick<SiteWindow, 'close'>>;
  pace: Pace;
  report(update: FicUpdate): void;
  // Consecutive failed reads before the site window counts as closed.
  readFailLimit?: number;
  // The person has the site window in front of them.
  siteShown?: () => boolean;
}

export type FicUpdate =
  | { state: 'working'; title: string | null; done: number; total: number | null }
  | { state: 'needs_you' };

export interface FicJob {
  key: string;
  site: 'ao3' | 'ffnet';
  url: string;
  title?: string;
}

export type FicEnd =
  | { end: 'finished'; path: string }
  // needed: the site asked for the person, who did not come in time.
  | { end: 'failed'; reason: string; blocked: boolean; needed?: boolean }
  | { end: 'cancelled' };

export const TOO_LONG = 'The page took too long.';
export const GONE = 'This fic is not on the site any more.';
export const SITE_CLOSED = 'The site window was closed.';

const SLOW_DOWN: Record<FicJob['site'], string> = {
  ao3: 'AO3 asked us to slow down. Try again later.',
  ffnet: 'FF.net asked us to slow down. Try again later.',
};

class Cancelled extends Error {}

// When a site shows a check, waits for it are longer for the next hour. When it asks us to slow down they stay longer
// for half a day, and grow each time it asks again: a long list must settle at a pace the site is fine with.
const SLOW_FOR_MS = 60 * 60_000;
const ASKED_FOR_MS = 12 * SLOW_FOR_MS;
const SLOW_TIMES = 2.2;
const SLOWEST_TIMES = 6;
const slow = new Map<FicJob['site'], { until: number; times: number }>();

function goSlow(site: FicJob['site']): void {
  const until = Math.max(Date.now() + SLOW_FOR_MS, slow.get(site)?.until ?? 0);
  slow.set(site, { until, times: slowTimes(site) > 1 ? slowTimes(site) : SLOW_TIMES });
}

export function askedToSlow(site: FicJob['site']): void {
  slow.set(site, { until: Date.now() + ASKED_FOR_MS, times: Math.min(SLOWEST_TIMES, slowTimes(site) > 1 ? slowTimes(site) * 1.5 : SLOW_TIMES) });
}

export function slowTimes(site: FicJob['site']): number {
  const s = slow.get(site);
  return s && Date.now() < s.until ? s.times : 1;
}

export function forgetSlow(): void {
  slow.clear();
}

// Out of sight, a page's own timers can slow down to one a minute. The shell sends a tick every second while fics are
// being fetched, and whichever comes first after the deadline ends the wait.
const TICK = 'atlas-tick';

export function sleep(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal.aborted) {
      reject(new Cancelled());
      return;
    }
    const until = Date.now() + ms;
    const stop = () => {
      clearTimeout(timer);
      window.removeEventListener(TICK, onTick);
      signal.removeEventListener('abort', onAbort);
    };
    const onAbort = () => {
      stop();
      reject(new Cancelled());
    };
    const onTick = () => {
      if (Date.now() < until) return;
      stop();
      resolve();
    };
    const timer = setTimeout(() => {
      stop();
      resolve();
    }, ms);
    window.addEventListener(TICK, onTick);
    signal.addEventListener('abort', onAbort, { once: true });
  });
}

// Waits for an answer of the app, but not for ever: a window that hangs must not take the Stop button with it.
export function within<T>(work: Promise<T>, ms: number, signal: AbortSignal): Promise<T> {
  return new Promise((resolve, reject) => {
    const late = new AbortController();
    const over = () => late.abort();
    signal.addEventListener('abort', over, { once: true });
    if (signal.aborted) over();
    const done = () => {
      signal.removeEventListener('abort', over);
      late.abort();
    };
    sleep(ms, late.signal).then(
      () => reject(new Error('No answer came in time.')),
      () => signal.aborted && reject(new Cancelled()),
    );
    work.then(resolve, reject).finally(done);
  });
}

// The same fic, and on FF.net the same chapter. Hosts and the rest of the address may differ.
export function samePage(got: string, wanted: string): boolean {
  const id = (u: string) => {
    const author = /\/u\/(\d+)/.exec(u);
    if (author) return `u${author[1]}`;
    const m = /\/(works|s)\/(\d+)(?:\/(\d+))?/.exec(u);
    return m && (m[1] === 'works' ? `w${m[2]}` : `s${m[2]}/${Number(m[3] ?? 1)}`);
  };
  const w = id(wanted);
  return w === null ? got === wanted : id(got) === w;
}

interface LoadedPage {
  url: string;
  html: string;
}

// Opens one page in the site window and waits until it is a fic. A check or login that stays too long asks the person
// to look (the window comes to the front); the wait limit does not count that time.
export async function loadPage(url: string, job: FicJob, signal: AbortSignal, deps: FetchDeps, want: 'fic' | 'list' = 'fic'): Promise<LoadedPage | FicEnd> {
  const { pace } = deps;
  // About four seconds of failed reads. A page change can fail a few in a row.
  const failLimit = deps.readFailLimit ?? Math.max(3, Math.ceil(4500 / pace.pollMs));
  await deps.site.open(url, job.title ?? (job.site === 'ao3' ? 'AO3' : 'FF.net'));
  let last = Date.now();
  let waited = 0;
  let needed = 0;
  let nonFic = 0;
  let needs = false;
  let readFails = 0;
  let again = 0;
  // Nothing is left to do in the window: it goes away by itself, however the page ended.
  const putAway = async () => {
    if (needs || deps.siteShown?.()) await deps.site.show(false).catch(() => {});
  };

  for (;;) {
    if (signal.aborted) throw new Cancelled();
    let read: SiteRead;
    try {
      read = await deps.site.read();
      readFails = 0;
    } catch {
      // A closed window fails every read at once. A slow answer fails once in a while; that is not a cancel.
      readFails += 1;
      if (readFails >= failLimit) {
        // The person closed the window in front of them. One that was out of sight broke, and a new one is tried, twice.
        if (needs || deps.siteShown?.() || !deps.site.close || again >= 2) return { end: 'cancelled' };
        again += 1;
        readFails = 0;
        await deps.site.close().catch(() => {});
        await sleep(1000, signal);
        await deps.site.open(url, job.title ?? (job.site === 'ao3' ? 'AO3' : 'FF.net'));
      }
      await sleep(pace.pollMs, signal);
      continue;
    }

    const now = Date.now();
    // Time the app was frozen or asleep does not count against the page.
    const dt = Math.min(now - last, pace.pollMs * 4);
    last = now;
    if (needs) needed += dt;
    else waited += dt;

    // Just after a page change the window can still answer with the page before it. That one is not ours.
    if ((read.kind === 'fic' || read.kind === 'list') && !samePage(read.url, url)) read = { ...read, kind: 'loading', html: null };

    if (read.kind === want && read.html) {
      await putAway();
      return { url: read.url, html: read.html };
    }
    if (read.kind === 'blocked') {
      askedToSlow(job.site);
      await putAway();
      return { end: 'failed', reason: SLOW_DOWN[job.site], blocked: true };
    }
    if (read.kind === 'missing') {
      await putAway();
      return { end: 'failed', reason: GONE, blocked: false };
    }

    if (read.kind === 'check' || read.kind === 'login' || read.kind === 'other') {
      // A page we do not know may still be on its way to the fic, so it gets longer.
      nonFic += read.kind === 'other' ? dt / 3 : dt;
      if (!needs && nonFic >= pace.needsAfterMs) {
        needs = true;
        if (read.kind === 'check') goSlow(job.site);
        await deps.site.show(true);
        deps.report({ state: 'needs_you' });
      }
    } else {
      nonFic = 0;
    }

    if ((!needs && waited > pace.waitLimitMs) || (needs && needed > pace.neededLimitMs)) {
      await putAway();
      return { end: 'failed', reason: TOO_LONG, blocked: false, needed: needs };
    }
    await sleep(pace.pollMs, signal);
  }
}

// Runs one fic from its first page to the EPUB. Ends with finished (the EPUB path), failed (with a plain reason),
// or cancelled. Waits are cancellable and run before each page loads.
export async function fetchFic(job: FicJob, signal: AbortSignal, deps: FetchDeps): Promise<FicEnd> {
  try {
    let step = await deps.begin(job.url);
    deps.report({ state: 'working', title: step.title, done: step.done, total: step.total });

    for (;;) {
      if (step.finished) return { end: 'finished', path: step.finished };
      if (!step.next_url) return { end: 'failed', reason: 'The fic came back with no next page.', blocked: false };
      if (step.wait_ms > 0) await sleep(step.wait_ms * slowTimes(job.site), signal);

      const loaded = await loadPage(step.next_url, job, signal, deps);
      if ('end' in loaded) {
        if (loaded.end === 'failed' && loaded.reason === GONE) await deps.drop(job.key);
        return loaded;
      }

      try {
        step = await deps.page(job.key, loaded.url, loaded.html);
      } catch (e) {
        // Chapters saved so far stay, so Try again goes on from here.
        return { end: 'failed', reason: errorText(e, 'This page could not be read. Try again.'), blocked: false };
      }
      deps.report({ state: 'working', title: step.title, done: step.done, total: step.total });
    }
  } catch (e) {
    if (e instanceof Cancelled || signal.aborted) return { end: 'cancelled' };
    return { end: 'failed', reason: errorText(e, 'The fic could not be fetched. Try again.'), blocked: false };
  }
}

interface SummaryDeps extends Pick<FetchDeps, 'site' | 'pace' | 'readFailLimit'> {
  readSummary(html: string, number: string): Promise<SummaryFound>;
  // Someone is waiting for it, so a check on the site may ask them. Otherwise a check just ends it.
  asked: boolean;
}

// FF.net's phone page leaves the summary out. The author's page has it: opened from the story page, at the usual pace.
// Null when it is not there. Throws a plain sentence when the site did not let us look.
export async function fetchSummary(storyUrl: string, signal: AbortSignal, deps: SummaryDeps): Promise<string | null> {
  const number = /\/s\/(\d+)/.exec(storyUrl)?.[1];
  if (!number) return null;
  const job: FicJob = { key: `ffnet-${number}`, site: 'ffnet', url: storyUrl };
  const inner: FetchDeps = {
    site: deps.asked ? deps.site : { ...deps.site, show: async () => {} },
    pace: deps.asked ? deps.pace : { ...deps.pace, neededLimitMs: 0 },
    readFailLimit: deps.readFailLimit,
    report: () => {},
    begin: () => Promise.reject(new Error()),
    page: () => Promise.reject(new Error()),
    drop: async () => {},
  };
  const load = async (url: string, want: 'fic' | 'list') => {
    await sleep((4000 + Math.random() * 3000) * slowTimes('ffnet'), signal);
    const page = await loadPage(url, job, signal, inner, want);
    if ('end' in page) throw new Error(page.end === 'failed' ? page.reason : SITE_CLOSED);
    return deps.readSummary(page.html, number);
  };
  const story = await load(storyUrl, 'fic');
  if (story.summary || !story.author_url) return story.summary;
  return (await load(story.author_url, 'list')).summary;
}

// Seconds left on FF.net: the chapters still to go, at the site's pace. AO3 has one page and no estimate.
export function secondsLeft(step: { done: number; total: number | null }, pace: Pace): number | null {
  if (step.total === null) return null;
  return Math.max(0, step.total - step.done) * pace.secondsPerChapter * slowTimes('ffnet');
}
