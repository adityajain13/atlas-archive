import type { SiteWindow } from '../api/backend';
import type { ListView, OwnListRead, ListedFic } from '../api/types';
import { errorText } from './errors';
import { seriesUrl } from './series';
import { askedToSlow, sleep, slowTimes, within, type Pace } from './fetcher';

// Reads a list of fics from a site: the person's AO3 bookmarks or FF.net favourites, or a series on AO3. For their own
// lists they sign in on the site's own page. The app turns the pages at reading pace. Plain code with no React, like
// lib/fetcher.ts.
export type ListKey = 'ao3' | 'ffnet' | `series-${string}`;

export function listStart(key: ListKey): string {
  if (key === 'ao3') return 'https://archiveofourown.org/users/login';
  if (key === 'ffnet') return 'https://www.fanfiction.net/favorites/story.php';
  return seriesUrl(key.slice('series-'.length));
}
export const listSite = (key: ListKey) => (key === 'ffnet' ? 'ffnet' : 'ao3');
const FF_LOGIN = 'https://www.fanfiction.net/login.php';
const LABEL = { ao3: 'AO3', ffnet: 'FF.net' };

// What the person has to do in the site's window. find: the app could not open the list itself.
export type ListNeed = 'sign_in' | 'check' | 'find';

interface OwnListDeps {
  site: Pick<SiteWindow, 'open' | 'readList' | 'show' | 'close'>;
  readPage(html: string, pageUrl: string): Promise<ListView>;
  pace: Pace;
  // The rest between two pages.
  gapMs: number;
  // null: nothing is asked of the person any more.
  need(what: ListNeed | null): void;
  // next: where the list goes on. The next page waits until this one has been dealt with.
  page(view: { name?: string | null; items: ListedFic[]; others: number; total: number | null; next: string | null }): void | Promise<void>;
}

// next: where to go on from, when it stopped on the way.
type OwnListEnd = { end: 'done' } | { end: 'stopped'; reason: string | null; next: string | null };

// The number of a page in its address; the first has none.
function pageNo(url: string): number {
  return Number(/[?&](?:page|p)=(\d+)/.exec(url)?.[1] ?? 1);
}

function bookmarksOf(account: string): string {
  return `https://archiveofourown.org/users/${account}/bookmarks`;
}

// How often a window that broke is opened again for one page.
const REOPEN = 2;
// How long the app may take over one thing it is asked to do with the site's window.
const ANSWER_MS = 15_000;

export async function readOwnList(key: ListKey, from: string | null, signal: AbortSignal, deps: OwnListDeps): Promise<OwnListEnd> {
  const { pace } = deps;
  const site = listSite(key);
  const start = listStart(key);
  const series = key.startsWith('series-');
  const failLimit = Math.max(3, Math.ceil(4500 / pace.pollMs));
  let target = from ?? start;
  let need: ListNeed | null = null;
  const ask = async (what: ListNeed | null) => {
    if (need === what) return;
    // The window comes up once. A second ask must not take the focus from someone typing in it.
    const show = (need === null) !== (what === null);
    need = what;
    deps.need(what);
    if (show) await within(deps.site.show(what !== null), ANSWER_MS, signal).catch(() => {});
  };
  // Just after a page change the window can still answer with the page before it.
  let before = '';
  let openedAt = 0;
  const open = async (url: string) => {
    before = await within(deps.site.readList(), ANSWER_MS, signal).then(
      (r) => r.url,
      () => '',
    );
    target = url;
    await within(deps.site.open(url, LABEL[site]), ANSWER_MS, signal).catch((e: unknown) => {
      if (signal.aborted) throw e;
      throw new Error(`The window for ${LABEL[site]} did not open. Close the app and open it again, then try once more. (${errorText(e, 'no reason given')})`);
    });
    openedAt = Date.now();
  };

  try {
    await open(target);
    // It may still be in front from a fic that needed it.
    await within(deps.site.show(false), ANSWER_MS, signal).catch(() => {});
    let opens = 1;
    let askedFf = false;
    let fails = 0;
    let again = 0;
    let odd = 0;
    let waited = 0;
    let needed = 0;
    for (;;) {
      if (signal.aborted) return { end: 'stopped', reason: null, next: target };
      await sleep(pace.pollMs, signal);
      if (need) needed += pace.pollMs;
      else waited += pace.pollMs;
      if (waited > pace.waitLimitMs || needed > pace.neededLimitMs) {
        await ask(null);
        return { end: 'stopped', reason: `${LABEL[site]} took too long. Try again.`, next: target };
      }
      let read: OwnListRead;
      try {
        read = await within(deps.site.readList(), ANSWER_MS, signal);
        fails = 0;
      } catch (e) {
        if (signal.aborted) throw e;
        fails += 1;
        if (fails < failLimit) continue;
        // The person closed the window in front of them. One that was out of sight went away by itself, or broke, and a
        // new one goes on from the same page.
        if (need || again >= REOPEN) return { end: 'stopped', reason: need ? 'The site window was closed.' : `The site window keeps closing. (${errorText(e, 'no reason given')})`, next: target };
        again += 1;
        fails = 0;
        await within(deps.site.close(), ANSWER_MS, signal).catch(() => {});
        await sleep(1000, signal);
        await open(target);
        continue;
      }
      if (read.kind === 'loading' || (read.url === before && Date.now() - openedAt < 5000)) continue;
      if (read.kind === 'blocked') {
        askedToSlow(site);
        await ask(null);
        return { end: 'stopped', reason: `${LABEL[site]} asked us to slow down. Go on in an hour.`, next: target };
      }

      if (read.kind === 'gone') {
        await ask(null);
        return { end: 'stopped', reason: 'AO3 does not have this series any more.', next: null };
      }

      if (read.kind === 'list' && read.html !== null) {
        const mine = series ? new URL(read.url).pathname === new URL(start).pathname : site === 'ffnet' || read.account === null || read.url.toLowerCase().includes(`/users/${read.account.toLowerCase()}/`);
        // Turning the pages, only the page asked for counts.
        if (mine && ((target === start && !series) || pageNo(read.url) === pageNo(target))) {
          await ask(null);
          const view = await within(deps.readPage(read.html, read.url), 60_000, signal);
          await deps.page(view);
          again = 0;
          if (!view.next) return { end: 'done' };
          target = view.next;
          await sleep(deps.gapMs * slowTimes(site), signal);
          await open(target);
          odd = 0;
          waited = 0;
          needed = 0;
          continue;
        }
      }
      if (read.kind === 'empty') {
        // The sign in page tells which it is: someone who is signed in is sent on from there, and comes back here.
        if (askedFf) {
          await ask(null);
          return { end: 'done' };
        }
        askedFf = true;
        await open(FF_LOGIN);
        odd = 0;
        continue;
      }
      if (read.kind === 'signed_in') {
        // Signed in, on another page: go to the list, at most twice.
        const list = key === 'ao3' && read.account ? bookmarksOf(read.account) : start;
        const wanted = pageNo(target) > 1 ? target : list;
        if (opens < 3) {
          await ask(null);
          await sleep(Math.min(deps.gapMs, 3000), signal);
          await open(wanted);
          opens += 1;
          odd = 0;
          continue;
        }
      }
      // A page can pass by on its way to another one, so nothing is asked at the first look.
      odd += pace.pollMs;
      if (odd >= (read.kind === 'sign_in' ? pace.pollMs * 3 : pace.needsAfterMs)) {
        await ask(read.kind === 'sign_in' ? 'sign_in' : read.kind === 'check' ? 'check' : 'find');
      }
    }
  } catch (e) {
    if (need) void deps.site.show(false).catch(() => {});
    if (signal.aborted) return { end: 'stopped', reason: null, next: target };
    return { end: 'stopped', reason: errorText(e, 'The list could not be read. Try again.'), next: target };
  }
}
