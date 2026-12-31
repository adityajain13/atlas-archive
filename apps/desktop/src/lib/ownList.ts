import type { SiteWindow } from '../api/backend';
import type { ListView, OwnListRead, ListedFic } from '../api/types';
import { errorText } from './errors';
import { sleep, slowTimes, type Pace } from './fetcher';

// Reads a person's own list from a site: AO3 bookmarks or FF.net favourites. The person signs in on the site's own
// page, and the app then turns the pages at reading pace. Plain code with no React, like lib/fetcher.ts.
export type ListSite = 'ao3' | 'ffnet';

export const LIST_START: Record<ListSite, string> = {
  ao3: 'https://archiveofourown.org/users/login',
  ffnet: 'https://www.fanfiction.net/favorites/story.php',
};
const LABEL: Record<ListSite, string> = { ao3: 'AO3', ffnet: 'FF.net' };

// What the person has to do in the site's window. find: the app could not open the list itself.
export type ListNeed = 'sign_in' | 'check' | 'find';

export interface OwnListDeps {
  site: Pick<SiteWindow, 'open' | 'readList' | 'show'>;
  readPage(html: string, pageUrl: string): Promise<ListView>;
  pace: Pace;
  // The rest between two pages.
  gapMs: number;
  // null: nothing is asked of the person any more.
  need(what: ListNeed | null): void;
  page(view: { items: ListedFic[]; others: number; total: number | null }): void;
}

// next: where to go on from, when it stopped on the way.
export type OwnListEnd = { end: 'done' } | { end: 'stopped'; reason: string | null; next: string | null };

// The number of a page in its address; the first has none.
function pageNo(url: string): number {
  return Number(/[?&](?:page|p)=(\d+)/.exec(url)?.[1] ?? 1);
}

function bookmarksOf(account: string): string {
  return `https://archiveofourown.org/users/${account}/bookmarks`;
}

export async function readOwnList(site: ListSite, from: string | null, signal: AbortSignal, deps: OwnListDeps): Promise<OwnListEnd> {
  const { pace } = deps;
  const failLimit = Math.max(3, Math.ceil(4500 / pace.pollMs));
  let target = from ?? LIST_START[site];
  let need: ListNeed | null = null;
  const ask = async (what: ListNeed | null) => {
    if (need === what) return;
    // The window comes up once. A second ask must not take the focus from someone typing in it.
    if ((need === null) !== (what === null)) await deps.site.show(what !== null).catch(() => {});
    need = what;
    deps.need(what);
  };
  // Just after a page change the window can still answer with the page before it.
  let before = '';
  let openedAt = 0;
  const open = async (url: string) => {
    before = await deps.site.readList().then(
      (r) => r.url,
      () => '',
    );
    target = url;
    await deps.site.open(url, LABEL[site]);
    openedAt = Date.now();
  };

  try {
    await open(target);
    // It may still be in front from a fic that needed it.
    await deps.site.show(false).catch(() => {});
    let opens = 1;
    let fails = 0;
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
        read = await deps.site.readList();
        fails = 0;
      } catch {
        fails += 1;
        if (fails >= failLimit) return { end: 'stopped', reason: 'The site window was closed.', next: target };
        continue;
      }
      if (read.kind === 'loading' || (read.url === before && Date.now() - openedAt < 5000)) continue;
      if (read.kind === 'blocked') {
        await ask(null);
        return { end: 'stopped', reason: `${LABEL[site]} asked us to slow down. Go on in an hour.`, next: target };
      }

      if (read.kind === 'list' && read.html !== null) {
        const mine = site === 'ffnet' || read.account === null || read.url.toLowerCase().includes(`/users/${read.account.toLowerCase()}/`);
        // Turning the pages, only the page asked for counts.
        if (mine && (target === LIST_START[site] || pageNo(read.url) === pageNo(target))) {
          await ask(null);
          const view = await deps.readPage(read.html, read.url);
          deps.page(view);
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
      if (read.kind === 'signed_in') {
        // Signed in, on another page: go to the list, at most twice.
        const list = site === 'ao3' && read.account ? bookmarksOf(read.account) : LIST_START[site];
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
    if (need) await deps.site.show(false).catch(() => {});
    if (signal.aborted) return { end: 'stopped', reason: null, next: target };
    return { end: 'stopped', reason: errorText(e, 'The list could not be read. Try again.'), next: target };
  }
}
