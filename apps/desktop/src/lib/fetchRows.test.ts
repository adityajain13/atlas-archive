import { describe, expect, it } from 'vitest';
import type { LinkView } from '../api/types';
import { REAL_PACE } from './fetcher';
import { failWaitingOnSite, gettingCount, newRow, shortAddress, statusText, summarise, timeLeftText, type FetchRow } from './fetchRows';

const ao3: LinkView = { key: 'ao3-101', site: 'ao3', url: 'https://archiveofourown.org/works/101', known: null };
const ff: LinkView = { key: 'ffnet-201', site: 'ffnet', url: 'https://www.fanfiction.net/s/201/1/', known: null };

function rowWith(state: FetchRow['state'], decided: FetchRow['decided'] = null): FetchRow {
  return { key: 'ffnet-201', site: 'ffnet', url: 'u', decided, state };
}

describe('fetch rows', () => {
  it('a link already in the library starts as already here, not waiting', () => {
    const row = newRow({ ...ao3, known: { fic_id: 7, title: 'Known', removed: false } });
    expect(row.state).toEqual({ status: 'already', fic_id: 7, title: 'Known', removed: false });
    expect(newRow(ao3).state).toEqual({ status: 'waiting' });
  });

  it('a short address names the site and the number until a title is known', () => {
    expect(shortAddress(newRow(ao3))).toBe('AO3 work 101');
    expect(shortAddress(newRow(ff))).toBe('FF.net story 201');
  });

  it('FF.net progress says the chapter and the time left, in words', () => {
    const text = statusText(rowWith({ status: 'working', done: 4, total: 28, title: 'Long' }), REAL_PACE);
    expect(text).toBe('Chapter 5 of 28, about 3 minutes left');
  });

  it('AO3 has no chapters to count', () => {
    expect(statusText(rowWith({ status: 'working', done: 0, total: null, title: null }), REAL_PACE)).toBe('Loading the page');
  });

  it('time left rounds to the nearest minute, and says less than a minute at the end', () => {
    expect(timeLeftText(30)).toBe('less than a minute left');
    expect(timeLeftText(60)).toBe('about 1 minute left');
    expect(timeLeftText(90)).toBe('about 2 minutes left');
    expect(timeLeftText(312)).toBe('about 5 minutes left');
  });

  it('an added fic says what was cut and what to review, with plain plurals', () => {
    expect(statusText(rowWith({ status: 'added', fic_id: 1, title: 'x', cut: 14, review: 2 }), REAL_PACE)).toBe(
      'Added. 14 notes cut, 2 parts to review.',
    );
    expect(statusText(rowWith({ status: 'added', fic_id: 1, title: 'x', cut: 1, review: 1 }), REAL_PACE)).toBe('Added. 1 note cut, 1 part to review.');
  });

  it('a failed fic says it was not added, then the reason', () => {
    expect(statusText(rowWith({ status: 'failed', reason: 'The page took too long.' }), REAL_PACE)).toBe(
      'Not added. The page took too long.',
    );
  });

  it('a newer copy shows both chapter counts, then what was chosen', () => {
    const state = { status: 'newer' as const, token: 't', fic_id: 1, title: 'x', old_chapters: 12, new_chapters: 14 };
    expect(statusText(rowWith(state), REAL_PACE)).toBe('Your copy has 12 chapters. The new copy has 14 chapters.');
    expect(statusText(rowWith(state, 'new'), REAL_PACE)).toBe('Using the new copy.');
    expect(statusText(rowWith(state, 'mine'), REAL_PACE)).toBe('Keeping your copy.');
  });

  it('the summary counts what is still running, and whether a page needs the person', () => {
    const rows = [
      rowWith({ status: 'added', fic_id: 1, title: 'x', cut: 0, review: 0 }),
      rowWith({ status: 'working', done: 1, total: 3, title: null }),
      rowWith({ status: 'waiting' }),
    ];
    expect(summarise(rows)).toEqual({ running: 2, finished: 1, needsYou: false });
    expect(summarise([rowWith({ status: 'needs_you' })]).needsYou).toBe(true);
  });

  it('a blocked site fails only its own waiting fics, with the reason; other sites and finished rows are kept', () => {
    const rows: FetchRow[] = [
      { key: 'ao3-1', site: 'ao3', url: 'a', decided: null, state: { status: 'added', fic_id: 1, title: 'Done', cut: 0, review: 0 } },
      { key: 'ao3-2', site: 'ao3', url: 'b', decided: null, state: { status: 'waiting' } },
      { key: 'ffnet-3', site: 'ffnet', url: 'c', decided: null, state: { status: 'waiting' } },
      { key: 'ao3-4', site: 'ao3', url: 'd', decided: null, state: { status: 'waiting' } },
    ];
    const out = failWaitingOnSite(rows, 'ao3', 'AO3 asked us to slow down. Try again later.');
    expect(out.map((r) => r.state.status)).toEqual(['added', 'failed', 'waiting', 'failed']);
    expect(out[1].state).toEqual({ status: 'failed', reason: 'AO3 asked us to slow down. Try again later.' });
  });
});

describe('gettingCount: the place in the session queue', () => {
  const fin = (key: string): FetchRow => ({ key, site: 'ffnet', url: '', decided: null, state: { status: 'added', fic_id: 1, title: 't', cut: 0, review: 0 } });
  const run = (key: string): FetchRow => ({ key, site: 'ffnet', url: '', decided: null, state: { status: 'working', done: 0, total: null, title: null } });

  it('with 330 PDFs, 13 finished and one running, it says 14 of 330', () => {
    const rows = [...Array.from({ length: 13 }, (_, i) => fin(`f${i}`)), run('r')];
    const waiting = Array.from({ length: 316 }, (_, i) => ({ key: `w${i}` }));
    expect(gettingCount(rows, [...waiting, { key: 'r' }])).toEqual({ done: 14, total: 330 });
  });

  it('a waiting entry whose row is running is counted once', () => {
    expect(gettingCount([run('a')], [{ key: 'a' }, { key: 'b' }])).toEqual({ done: 1, total: 2 });
  });
});
