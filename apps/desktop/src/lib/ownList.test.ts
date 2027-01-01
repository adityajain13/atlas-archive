import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ListView, OwnListRead } from '../api/types';
import { forgetSlow, type Pace } from './fetcher';
import { listStart, readOwnList, type ListKey, type ListNeed } from './ownList';

beforeEach(() => {
  vi.useFakeTimers();
  forgetSlow();
});
afterEach(() => {
  vi.useRealTimers();
});

const PACE: Pace = { pollMs: 100, needsAfterMs: 400, waitLimitMs: 20_000, neededLimitMs: 60_000, secondsPerChapter: 7 };
const HOME = 'https://archiveofourown.org/users/quay/bookmarks';

// answer: what the window shows at an address, by the number of looks at it since it was opened.
function run(site: ListKey, answer: (url: string, look: number) => Partial<OwnListRead> | null, pages: Record<string, string | null>, from: string | null = null) {
  const opened: { url: string; at: number }[] = [];
  const shows: boolean[] = [];
  const needs: (ListNeed | null)[] = [];
  const read: string[] = [];
  let url = 'https://archiveofourown.org/works/1';
  let look = 0;
  const abort = new AbortController();
  const end = readOwnList(site, from, abort.signal, {
    site: {
      open: async (u) => {
        opened.push({ url: u, at: Date.now() });
        url = u;
        look = 0;
      },
      readList: async () => {
        look += 1;
        const a = answer(url, look);
        if (!a) throw new Error('The site window is closed.');
        return { kind: 'loading', url, html: null, account: null, ...a };
      },
      show: async (b) => void shows.push(b),
      close: async () => {},
    },
    readPage: async (_h, u): Promise<ListView> => {
      read.push(u);
      return { items: [], next: pages[u] ?? null, total: null, others: 0 };
    },
    pace: PACE,
    gapMs: 8000,
    need: (n) => needs.push(n),
    page: () => {},
  });
  return { end, opened, shows, needs, read, abort };
}

it('waits for the person to sign in, then turns the pages of their bookmarks with a rest between them', async () => {
  const r = run(
    'ao3',
    (url, look) => {
      if (url === listStart('ao3')) return look < 20 ? { kind: 'sign_in' } : { kind: 'signed_in', account: 'quay', url: 'https://archiveofourown.org/users/quay' };
      return { kind: 'list', html: '<li></li>', account: 'quay' };
    },
    { [HOME]: `${HOME}?page=2` },
  );
  await vi.advanceTimersByTimeAsync(60_000);
  expect(await r.end).toEqual({ end: 'done' });
  expect(r.opened.map((o) => o.url)).toEqual([listStart('ao3'), HOME, `${HOME}?page=2`]);
  expect(r.opened[2].at - r.opened[1].at).toBeGreaterThanOrEqual(8000);
  expect(r.read).toEqual([HOME, `${HOME}?page=2`]);
  expect(r.needs).toEqual(['sign_in', null]);
  expect(r.shows, 'up once, and put away').toEqual([false, true, false]);
});

it("does not take another person's bookmarks, or the page before the one asked for", async () => {
  const other = 'https://archiveofourown.org/users/someone/bookmarks';
  const r = run('ao3', (_url, look) => (look < 30 ? { kind: 'list', html: 'x', account: 'quay', url: look < 10 ? HOME : other } : { kind: 'list', html: 'x', account: 'quay', url: `${HOME}?page=3` }), {}, `${HOME}?page=3`);
  await vi.advanceTimersByTimeAsync(20_000);
  expect(await r.end).toEqual({ end: 'done' });
  expect(r.read).toEqual([`${HOME}?page=3`]);
});

it('says where to go on from when the site asks to slow down, and when the window is closed', async () => {
  const slow = run('ffnet', () => ({ kind: 'blocked' }), {}, `${listStart('ffnet')}?p=4`);
  await vi.advanceTimersByTimeAsync(20_000);
  expect(await slow.end).toEqual({ end: 'stopped', reason: 'FF.net asked us to slow down. Go on in an hour.', next: `${listStart('ffnet')}?p=4` });
  const shut = run('ffnet', () => null, {});
  await vi.advanceTimersByTimeAsync(20_000);
  expect(await shut.end).toMatchObject({ end: 'stopped', reason: expect.stringContaining('keeps closing') });
});

it('asks for the profile when FF.net does not open the list, and reads the favourites there', async () => {
  const profile = 'https://www.fanfiction.net/u/5/ila';
  let there = false;
  const r = run('ffnet', () => (there ? { kind: 'list', html: 'x', url: profile } : { kind: 'signed_in', url: 'https://www.fanfiction.net/' }), {});
  await vi.advanceTimersByTimeAsync(30_000);
  expect(r.needs).toEqual(['find']);
  there = true;
  await vi.advanceTimersByTimeAsync(2000);
  expect(await r.end).toEqual({ end: 'done' });
  expect(r.read).toEqual([profile]);
});

it('stops at once when the person says so', async () => {
  const r = run('ao3', () => ({ kind: 'sign_in' }), {});
  await vi.advanceTimersByTimeAsync(2000);
  r.abort.abort();
  await vi.advanceTimersByTimeAsync(200);
  expect(await r.end).toMatchObject({ end: 'stopped', reason: null });
  expect(r.shows.at(-1)).toBe(false);
});

it('turns the pages of a series without a sign in, and says when it is gone', async () => {
  const start = 'https://archiveofourown.org/series/77';
  const r = run('series-77', (url) => ({ kind: 'list', html: '<li></li>', url }), { [start]: `${start}?page=2` });
  await vi.advanceTimersByTimeAsync(60_000);
  expect(await r.end).toEqual({ end: 'done' });
  expect(r.read).toEqual([start, `${start}?page=2`]);
  expect(r.needs).toEqual([]);

  const gone = run('series-78', () => ({ kind: 'gone' }), {});
  await vi.advanceTimersByTimeAsync(5000);
  expect(await gone.end).toMatchObject({ end: 'stopped', reason: expect.stringContaining('any more') });

  // One for people with an account: they sign in, and it goes back to the series.
  const locked = run('series-79', (url, look) => (look < 8 && locked.opened.length < 2 ? { kind: 'sign_in' } : locked.opened.length < 2 ? { kind: 'signed_in', account: 'quay' } : { kind: 'list', html: '<li></li>', url }), {});
  await vi.advanceTimersByTimeAsync(60_000);
  expect(await locked.end).toEqual({ end: 'done' });
  expect(locked.needs).toEqual(['sign_in', null]);
  expect(locked.opened.map((o) => o.url)).toEqual(['https://archiveofourown.org/series/79', 'https://archiveofourown.org/series/79']);
});

it('stops at once when it is asked to, even when the window never answers, and says so when it does not open', async () => {
  const abort = new AbortController();
  const never = new Promise<never>(() => {});
  const deps = { site: { open: () => never, readList: () => Promise.reject(new Error('closed')), show: async () => {}, close: async () => {} }, readPage: () => never, pace: PACE, gapMs: 0, need: () => {}, page: () => {} };
  const end = readOwnList('ao3', null, abort.signal, deps);
  await vi.advanceTimersByTimeAsync(2000);
  abort.abort();
  expect(await end).toMatchObject({ end: 'stopped', reason: null });
  const late = readOwnList('ao3', null, new AbortController().signal, deps);
  await vi.advanceTimersByTimeAsync(20_000);
  expect(await late).toMatchObject({ end: 'stopped', reason: expect.stringContaining('did not open') });
});

it('does not take the empty favourites of someone who is not signed in for an empty list', async () => {
  const LOGIN = 'https://www.fanfiction.net/login.php';
  let signed = false;
  let full = true;
  const site = (url: string, look: number): Partial<OwnListRead> => {
    if (url === LOGIN) {
      if (!signed && look < 20) return { kind: 'sign_in' };
      signed = true;
      return { kind: 'signed_in', url: 'https://www.fanfiction.net/account/settings.php' };
    }
    return signed && full ? { kind: 'list', html: '<table></table>' } : { kind: 'empty' };
  };
  const r = run('ffnet', site, {});
  await vi.advanceTimersByTimeAsync(60_000);
  expect(await r.end).toEqual({ end: 'done' });
  expect(r.opened.map((o) => o.url)).toEqual([listStart('ffnet'), LOGIN, listStart('ffnet')]);
  expect(r.needs).toEqual(['sign_in', null]);
  expect(r.read).toHaveLength(1);
  // Signed in, with no favourites at all.
  full = false;
  const none = run('ffnet', site, {});
  await vi.advanceTimersByTimeAsync(60_000);
  expect(await none.end).toEqual({ end: 'done' });
  expect(none.needs).toEqual([]);
});

it('opens a window that broke again, and goes on from the same page', async () => {
  let broke = false;
  const r = run('ao3', (url, look) => {
    if (url === listStart('ao3')) return { kind: 'signed_in', account: 'quay' };
    if (url.endsWith('page=2') && !broke) {
      if (look === 45) broke = true;
      return null;
    }
    return { kind: 'list', html: '<li></li>', account: 'quay', url };
  }, { [HOME]: `${HOME}?page=2` });
  await vi.advanceTimersByTimeAsync(90_000);
  expect(await r.end).toEqual({ end: 'done' });
  expect(r.read).toEqual([HOME, `${HOME}?page=2`]);
  expect(r.opened.filter((o) => o.url.endsWith('page=2')).length).toBeGreaterThan(1);
});
