import { describe, expect, it, vi } from 'vitest';
import type { CheckStep, DueCheck, SiteRead } from '../api/types';
import { checkReasonOf, checkWords, gapAfterCheck, runCheck, type CheckDeps } from './checks';
import { FAST_PACE, GONE, TOO_LONG } from './fetcher';

const due: DueCheck = { fic_id: 7, site: 'ffnet', url: 'https://www.fanfiction.net/s/7/3/', title: 'Invented Lantern Road' };

// A fake site window: each open() shows the next page from the list, and read() returns it as a fic page.
function fakeSite(pages: Array<SiteRead['kind']>) {
  let i = 0;
  let current: SiteRead = { kind: 'loading', url: '', html: null };
  return {
    open: vi.fn(async (url: string) => {
      current = { kind: pages[i] ?? 'fic', url, html: '<html>page</html>' };
      i += 1;
    }),
    read: vi.fn(async () => current),
    show: vi.fn(async () => {}),
  };
}

function deps(site: ReturnType<typeof fakeSite>, steps: CheckStep[]): CheckDeps {
  let n = 0;
  return {
    begin: vi.fn(),
    page: vi.fn(),
    drop: vi.fn(),
    site,
    pace: { ...FAST_PACE, pollMs: 1 },
    report: () => {},
    checkPage: vi.fn(async () => steps[n++]),
    checkFailed: vi.fn(async () => {}),
  };
}

describe('checks: the page side', () => {
  it('ends on the first page when the answer says so', async () => {
    const site = fakeSite(['fic']);
    const d = deps(site, [{ next_url: null, wait_ms: 0, done: { result: 'same', added: 0 } }]);
    const r = await runCheck(due, new AbortController().signal, d);
    expect(r).toEqual({ result: 'same', added: 0 });
    expect(d.checkPage).toHaveBeenCalledTimes(1);
  });

  it('follows each next page in turn, so a check with three new chapters resumes between them', async () => {
    const site = fakeSite(['fic', 'fic', 'fic']);
    const d = deps(site, [
      { next_url: 'https://www.fanfiction.net/s/7/4/', wait_ms: 0, done: null },
      { next_url: 'https://www.fanfiction.net/s/7/5/', wait_ms: 0, done: null },
      { next_url: null, wait_ms: 0, done: { result: 'added', added: 3 } },
    ]);
    const r = await runCheck(due, new AbortController().signal, d);
    expect(r).toEqual({ result: 'added', added: 3 });
    expect(site.open).toHaveBeenCalledTimes(3);
    expect(site.open.mock.calls.map((c) => c[0])).toEqual([due.url, 'https://www.fanfiction.net/s/7/4/', 'https://www.fanfiction.net/s/7/5/']);
  });

  it('records a fic gone from the site as missing, and keeps the copy', async () => {
    const site = fakeSite(['missing']);
    const d = deps(site, []);
    const r = await runCheck(due, new AbortController().signal, d);
    expect(r).toEqual({ failed: 'missing' });
    expect(d.checkFailed).toHaveBeenCalledWith(7, 'missing');
  });

  it('maps failed page reasons to the reasons the Rust half takes', () => {
    expect(checkReasonOf({ end: 'failed', reason: GONE, blocked: false })).toBe('missing');
    expect(checkReasonOf({ end: 'failed', reason: TOO_LONG, blocked: false })).toBe('timeout');
    expect(checkReasonOf({ end: 'failed', reason: 'slow', blocked: true })).toBe('blocked');
    expect(checkReasonOf({ end: 'failed', reason: 'check', blocked: false })).toBe('check');
  });
});

describe('checks: a fic added during a check runs after the current page', () => {
  it('pauses after the page in hand and resumes at the next one', async () => {
    const site = fakeSite(['fic', 'fic', 'fic']);
    let waiting = true;
    const d = deps(site, [
      { next_url: 'https://www.fanfiction.net/s/7/4/', wait_ms: 0, done: null },
      { next_url: 'https://www.fanfiction.net/s/7/5/', wait_ms: 0, done: null },
      { next_url: null, wait_ms: 0, done: { result: 'added', added: 3 } },
    ]);
    d.yieldNow = () => waiting;
    const first = await runCheck(due, new AbortController().signal, d);
    expect(first).toEqual({ paused: { url: 'https://www.fanfiction.net/s/7/4/' } });
    expect(d.checkPage).toHaveBeenCalledTimes(1);
    // The queue comes back to it later: the check picks up from the paused address.
    waiting = false;
    const resumed = await runCheck({ ...due, url: 'https://www.fanfiction.net/s/7/4/' }, new AbortController().signal, d);
    expect(resumed).toEqual({ result: 'added', added: 3 });
    expect(site.open.mock.calls[1][0]).toBe('https://www.fanfiction.net/s/7/4/');
  });
});

describe('checks: the words and the gap', () => {
  it('says what the check found in plain words', () => {
    expect(checkWords('same', 0)).toBe('No new chapters.');
    expect(checkWords('added', 1)).toBe('1 new chapter added.');
    expect(checkWords('added', 2)).toBe('2 new chapters added.');
    expect(checkWords('asks', 0)).toBe('Chapters you already have were changed. Your copy is kept until you choose.');
    expect(checkWords('cannot', 0)).toBe('The chapters on the site do not line up with your copy, so nothing was added.');
    expect(checkWords('failed', 0, 'missing', 'FF.net')).toBe('This fic is not on FF.net any more. Your copy is safe.');
  });

  it('waits between 20 and 40 seconds after a check', () => {
    expect(gapAfterCheck(0)).toBe(20_000);
    expect(gapAfterCheck(1)).toBe(40_000);
    expect(gapAfterCheck(0.5)).toBe(30_000);
  });
});
