import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SiteWindow } from '../api/backend';
import type { FetchStep, SiteKind, SiteRead } from '../api/types';
import { askedToSlow, FAST_PACE, fetchFic, fetchSummary, forgetSlow, GONE, secondsLeft, slowTimes, samePage, SITE_CLOSED, TOO_LONG, type FetchDeps, type FicJob, type FicUpdate, type Pace } from './fetcher';

// Times are fake: the driver's waits and clock are driven by vi.advanceTimersByTimeAsync.
beforeEach(() => {
  vi.useFakeTimers();
  forgetSlow();
});
afterEach(() => {
  vi.useRealTimers();
});

const PACE: Pace = { pollMs: 100, needsAfterMs: 400, waitLimitMs: 2000, neededLimitMs: 60_000, secondsPerChapter: 13 };
const AO3: FicJob = { key: 'ao3-1', site: 'ao3', url: 'https://archiveofourown.org/works/1?view_full_work=true&view_adult=true', title: 'T' };
const FF: FicJob = { key: 'ffnet-2', site: 'ffnet', url: 'https://www.fanfiction.net/s/2/1/', title: 'U' };

function step(over: Partial<FetchStep>): FetchStep {
  return { key: 'ao3-1', site: 'ao3', title: null, done: 0, total: null, next_url: null, wait_ms: 0, finished: null, ...over };
}

// A fake site window. Reads follow the script of kinds (the last one repeats). It records opens and shows.
function fakeSite(kinds: SiteKind[], opts: { throwReads?: number } = {}) {
  const opened: string[] = [];
  const shows: boolean[] = [];
  let url = '';
  let n = 0;
  let throws = opts.throwReads ?? 0;
  const site: Pick<SiteWindow, 'open' | 'read' | 'show'> = {
    async open(u) {
      opened.push(u);
      url = u;
      n = 0;
    },
    async read(): Promise<SiteRead> {
      if (throws > 0) {
        throws -= 1;
        throw new Error('The site window is closed.');
      }
      const kind = kinds[Math.min(n, kinds.length - 1)];
      n += 1;
      return { kind, url, html: kind === 'fic' ? '<dl class="work meta">x</dl>' : null };
    },
    async show(b) {
      shows.push(b);
    },
  };
  return { site, opened, shows };
}

function deps(site: Pick<SiteWindow, 'open' | 'read' | 'show'>, overrides: Partial<FetchDeps> = {}) {
  const updates: FicUpdate[] = [];
  const drops: string[] = [];
  const pages: string[] = [];
  const d: FetchDeps = {
    begin: vi.fn(async () => step({ next_url: AO3.url })),
    page: vi.fn(async (_k, u) => {
      pages.push(u);
      return step({ finished: '/incoming/ao3-1.epub' });
    }),
    drop: vi.fn(async (k) => {
      drops.push(k);
    }),
    site,
    pace: PACE,
    report: (u) => updates.push(u),
    ...overrides,
  };
  return { d, updates, drops, pages };
}

describe('fetchFic: order and waits', () => {
  it('waits before each page, opens it, and stops at the EPUB', async () => {
    const f = fakeSite(['fic']);
    const { d } = deps(f.site, {
      begin: vi.fn(async () => step({ total: 2, done: 0, next_url: 'https://x/1', wait_ms: 1000 })),
      page: vi.fn(async (_k, u) =>
        u === 'https://x/1'
          ? step({ total: 2, done: 1, next_url: 'https://x/2', wait_ms: 2000 })
          : step({ total: 2, done: 2, finished: '/incoming/job-1/ffnet-2.epub' }),
      ),
    });

    const run = fetchFic(FF, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(999);
    expect(f.opened).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(f.opened).toEqual(['https://x/1']);
    await vi.advanceTimersByTimeAsync(2000);
    expect(f.opened).toEqual(['https://x/1', 'https://x/2']);

    expect(await run).toEqual({ end: 'finished', path: '/incoming/job-1/ffnet-2.epub' });
  });

  it('reports the title and progress as pages arrive', async () => {
    const f = fakeSite(['fic']);
    const { d, updates } = deps(f.site, {
      begin: vi.fn(async () => step({ total: 2, done: 0, title: 'Ferry', next_url: 'https://x/1' })),
      page: vi.fn(async () => step({ total: 2, done: 2, title: 'Ferry', finished: '/p.epub' })),
    });
    await fetchFic({ ...FF }, new AbortController().signal, d);
    expect(updates[0]).toEqual({ state: 'working', title: 'Ferry', done: 0, total: 2 });
    expect(updates.at(-1)).toEqual({ state: 'working', title: 'Ferry', done: 2, total: 2 });
  });

  it('resumes from saved pages: the first page asked for is the next one after done', async () => {
    const f = fakeSite(['fic']);
    const { d, updates } = deps(f.site, {
      begin: vi.fn(async () => step({ key: 'ffnet-2', site: 'ffnet', done: 2, total: 3, next_url: 'https://x/3' })),
      page: vi.fn(async () => step({ key: 'ffnet-2', site: 'ffnet', done: 3, total: 3, finished: '/p.epub' })),
    });
    const run = fetchFic(FF, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(0);
    expect(updates[0]).toEqual({ state: 'working', title: null, done: 2, total: 3 });
    expect(await run).toEqual({ end: 'finished', path: '/p.epub' });
    expect(f.opened).toEqual(['https://x/3']);
  });
});

describe('fetchFic: the person is needed', () => {
  it('a human check: the window comes to the front, then goes back when the fic shows', async () => {
    const f = fakeSite(['check', 'check', 'check', 'check', 'check', 'check', 'fic']);
    const { d, updates } = deps(f.site);
    const run = fetchFic(AO3, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(2000);
    expect(f.shows).toEqual([true, false]);
    expect(updates).toContainEqual({ state: 'needs_you' });
    expect(await run).toEqual({ end: 'finished', path: '/incoming/ao3-1.epub' });
  });

  it('a check that clears before four seconds does not bring the window forward', async () => {
    const f = fakeSite(['check', 'check', 'fic']);
    const { d } = deps(f.site, { pace: { ...PACE, needsAfterMs: 4000 } });
    const run = fetchFic(AO3, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(1000);
    expect(f.shows).toEqual([]);
    expect((await run).end).toBe('finished');
  });

  it('the window goes away by itself when the page turns out to be gone', async () => {
    const f = fakeSite(['check', 'check', 'check', 'check', 'check', 'check', 'missing']);
    const { d } = deps(f.site);
    const run = fetchFic(FF, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(2000);
    expect((await run).end).toBe('failed');
    expect(f.shows).toEqual([true, false]);
  });

  it('a window the person opened goes away when its page is read', async () => {
    const f = fakeSite(['fic']);
    const { d } = deps(f.site, { siteShown: () => true });
    const run = fetchFic(AO3, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(500);
    expect((await run).end).toBe('finished');
    expect(f.shows).toEqual([false]);
  });

  it('a login page counts as needing the person too', async () => {
    const f = fakeSite(['login']);
    const { d, updates } = deps(f.site, { pace: { ...PACE, waitLimitMs: 1_000_000, neededLimitMs: 1000 } });
    const run = fetchFic(AO3, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(600);
    expect(updates).toContainEqual({ state: 'needs_you' });
    await vi.advanceTimersByTimeAsync(1500);
    expect(await run).toEqual({ end: 'failed', reason: TOO_LONG, blocked: false, needed: true });
  });
});

describe('fetchFic: plain failures', () => {
  it('blocked: the fic fails and says the site asked to slow down, flagged as blocked', async () => {
    const f = fakeSite(['blocked']);
    const { d } = deps(f.site);
    const run = fetchFic(AO3, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(0);
    expect(await run).toEqual({ end: 'failed', reason: 'AO3 asked us to slow down. Try again later.', blocked: true });
  });

  it('blocked on FF.net names FF.net', async () => {
    const f = fakeSite(['blocked']);
    const { d } = deps(f.site, { page: vi.fn() });
    const run = fetchFic(FF, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(0);
    expect(await run).toEqual({ end: 'failed', reason: 'FF.net asked us to slow down. Try again later.', blocked: true });
  });

  it('missing: the fic is not on the site, and saved pages are dropped', async () => {
    const f = fakeSite(['missing']);
    const { d, drops } = deps(f.site);
    const run = fetchFic(AO3, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(0);
    expect(await run).toEqual({ end: 'failed', reason: GONE, blocked: false });
    expect(drops).toEqual(['ao3-1']);
  });

  it('no fic page within the wait limit: the page took too long', async () => {
    const f = fakeSite(['loading']);
    const { d } = deps(f.site);
    const run = fetchFic(AO3, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(2500);
    expect(await run).toEqual({ end: 'failed', reason: TOO_LONG, blocked: false, needed: false });
  });

  it('a page the reader cannot use fails with the Rust sentence and keeps the saved pages', async () => {
    const f = fakeSite(['fic']);
    const { d, drops } = deps(f.site, {
      page: vi.fn(async () => {
        throw new Error('This fic came back with no story text.');
      }),
    });
    const run = fetchFic(AO3, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(0);
    expect(await run).toEqual({ end: 'failed', reason: 'This fic came back with no story text.', blocked: false });
    expect(drops).toEqual([]);
  });

  it('a window that fails every read is closed: the fic is cancelled, not failed', async () => {
    const f = fakeSite(['fic'], { throwReads: 99 });
    const { d } = deps(f.site);
    const run = fetchFic(AO3, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(5000);
    expect(await run).toEqual({ end: 'cancelled' });
    expect(SITE_CLOSED).toBe('The site window was closed.');
  });

  it('one slow answer does not cancel: the next read carries on', async () => {
    const f = fakeSite(['fic'], { throwReads: 1 });
    const { d } = deps(f.site);
    const run = fetchFic(AO3, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(1000);
    expect((await run).end).toBe('finished');
  });
});

describe('fetchFic: cancelling', () => {
  it('cancel during a wait: the next page is never opened', async () => {
    const f = fakeSite(['fic']);
    const ctl = new AbortController();
    const { d } = deps(f.site, {
      begin: vi.fn(async () => step({ total: 3, next_url: 'https://x/1', wait_ms: 5000 })),
    });
    const run = fetchFic(FF, ctl.signal, d);
    await vi.advanceTimersByTimeAsync(1000);
    ctl.abort();
    expect(await run).toEqual({ end: 'cancelled' });
    expect(f.opened).toEqual([]);
  });

  it('cancel while a page is loading: ends cancelled and does not go on', async () => {
    const f = fakeSite(['loading']);
    const ctl = new AbortController();
    const { d, pages } = deps(f.site);
    const run = fetchFic(AO3, ctl.signal, d);
    await vi.advanceTimersByTimeAsync(500);
    ctl.abort();
    expect(await run).toEqual({ end: 'cancelled' });
    expect(pages).toEqual([]);
  });

  it('a fic cancelled before it starts never calls the backend', async () => {
    const f = fakeSite(['fic']);
    const ctl = new AbortController();
    ctl.abort();
    const { d } = deps(f.site);
    expect(await fetchFic(AO3, ctl.signal, d)).toEqual({ end: 'cancelled' });
  });
});

describe('fetchFic: the default pace', () => {
  it('the fast pace used by the browser mock still has the same limits', () => {
    expect(FAST_PACE.waitLimitMs).toBe(60_000);
    expect(FAST_PACE.neededLimitMs).toBe(600_000);
  });
});

describe('samePage', () => {
  it('compares the fic, and the chapter on FF.net', () => {
    const ff = 'https://www.fanfiction.net/s/2/3/';
    expect(samePage('https://m.fanfiction.net/s/2/3/Some-Title', ff)).toBe(true);
    expect(samePage('https://www.fanfiction.net/s/2/2/', ff)).toBe(false);
    expect(samePage('https://www.fanfiction.net/s/9/3/', ff)).toBe(false);
    expect(samePage('https://archiveofourown.org/works/1/chapters/7', AO3.url)).toBe(true);
    expect(samePage('about:blank', AO3.url)).toBe(false);
  });

  it('a read of the page before is not taken for the new one', async () => {
    const f = fakeSite(['fic']);
    let reads = 0;
    const site = {
      ...f.site,
      read: async () => {
        reads += 1;
        const url = reads < 3 ? 'https://www.fanfiction.net/s/2/1/' : 'https://www.fanfiction.net/s/2/2/';
        return { kind: 'fic' as const, url, html: 'x' };
      },
    };
    const { d, pages } = deps(site, { begin: vi.fn(async () => step({ next_url: 'https://www.fanfiction.net/s/2/2/' })) });
    const p = fetchFic(FF, new AbortController().signal, d);
    await vi.advanceTimersByTimeAsync(1000);
    expect((await p).end).toBe('finished');
    expect(pages).toEqual(['https://www.fanfiction.net/s/2/2/']);
  });
});

it('a tick from the shell ends a wait whose own timer is late', async () => {
  const f = fakeSite(['fic']);
  const { d } = deps(f.site, { begin: vi.fn(async () => step({ next_url: AO3.url, wait_ms: 9000 })) });
  const p = fetchFic(AO3, new AbortController().signal, d);
  await vi.advanceTimersByTimeAsync(0);
  window.dispatchEvent(new Event('atlas-tick'));
  await vi.advanceTimersByTimeAsync(0);
  expect(f.opened).toEqual([]);
  // The clock moves on, the page's timer does not.
  vi.setSystemTime(Date.now() + 9000);
  window.dispatchEvent(new Event('atlas-tick'));
  await vi.advanceTimersByTimeAsync(0);
  expect(f.opened).toEqual([AO3.url]);
  await vi.advanceTimersByTimeAsync(1000);
  expect((await p).end).toBe('finished');
});

describe('slowing down', () => {
  it('a site that asks us to slow down gets longer waits for half a day, longer still when it asks again, and only that site', async () => {
    const { d } = deps(fakeSite(['blocked']).site, { begin: async () => step({ next_url: FF.url }) });
    await fetchFic(FF, new AbortController().signal, d);
    expect(slowTimes('ffnet')).toBeGreaterThan(2);
    expect(slowTimes('ao3')).toBe(1);
    expect(secondsLeft({ done: 0, total: 10 }, PACE)).toBeGreaterThan(260);

    const f = fakeSite(['fic']);
    const again = deps(f.site, { begin: async () => step({ next_url: FF.url, wait_ms: 1000 }) });
    const run = fetchFic(FF, new AbortController().signal, again.d);
    await vi.advanceTimersByTimeAsync(2000);
    expect(f.opened).toEqual([]);
    await vi.advanceTimersByTimeAsync(400);
    expect(f.opened).toEqual([FF.url]);
    await run;

    await vi.advanceTimersByTimeAsync(60 * 60_000);
    expect(slowTimes('ffnet')).toBeCloseTo(2.2);
    for (let i = 0; i < 5; i += 1) askedToSlow('ffnet');
    expect(slowTimes('ffnet')).toBe(6);
    await vi.advanceTimersByTimeAsync(12 * 60 * 60_000);
    expect(slowTimes('ffnet')).toBe(1);
  });
});

describe('fetchSummary', () => {
  const STORY = 'https://www.fanfiction.net/s/2/1/';
  const AUTHOR = 'https://m.fanfiction.net/u/7/';

  function site(kindOf: (url: string) => SiteKind) {
    const opened: string[] = [];
    const shows: boolean[] = [];
    return {
      opened,
      shows,
      site: {
        async open(u: string) {
          opened.push(u);
        },
        async read(): Promise<SiteRead> {
          const url = opened[opened.length - 1];
          const kind = kindOf(url);
          return { kind, url: url === AUTHOR ? `${AUTHOR}A-Name` : url, html: kind === 'fic' || kind === 'list' ? url : null };
        },
        async show(b: boolean) {
          shows.push(b);
        },
      },
    };
  }
  const readSummary = async (html: string) => (html === STORY ? { summary: null, author_url: AUTHOR } : { summary: 'Found.', author_url: null });

  it('goes from the story page to its author when the story page has none', async () => {
    const f = site((u) => (u === AUTHOR ? 'list' : 'fic'));
    const run = fetchSummary(STORY, new AbortController().signal, { site: f.site, pace: PACE, readSummary, asked: false });
    await vi.advanceTimersByTimeAsync(3900);
    expect(f.opened).toEqual([]);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(await run).toBe('Found.');
    expect(f.opened).toEqual([STORY, AUTHOR]);
  });

  it('nobody asked: a check ends it, and the site window never comes forward', async () => {
    const f = site(() => 'check');
    const run = fetchSummary(STORY, new AbortController().signal, { site: f.site, pace: PACE, readSummary, asked: false }).catch((e: Error) => e.message);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(await run).toBe(TOO_LONG);
    expect(f.shows).toEqual([]);
  });
});
