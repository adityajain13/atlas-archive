import { describe, expect, it } from 'vitest';
import { doneText, fetchNotice } from './fetchNotice';
import { summarise, type FetchRow } from './fetchRows';

const row = (key: string, state: FetchRow['state'], site: FetchRow['site'] = 'ffnet') =>
  ({ key, site, url: `https://www.fanfiction.net/s/${key}/1/`, state }) as FetchRow;
const of = (rows: FetchRow[]) => fetchNotice(rows, summarise(rows));

describe('the notification', () => {
  it('says which fic and chapter', () => {
    const n = of([
      row('1', { status: 'added', fic_id: 1, title: 'A', cut: 0, review: 0 }),
      row('2', { status: 'working', done: 4, total: 28, title: 'Quay Ledger' }),
      row('3', { status: 'waiting' }),
    ]);
    expect(n?.title).toBe('Getting 2 of 3');
    expect(n?.text).toContain('Quay Ledger: Chapter 5 of 28');
    expect(n?.needsYou).toBe(false);
  });

  it('asks for the person', () => {
    const n = of([row('1', { status: 'needs_you' }, 'ao3')]);
    expect(n).toEqual({ title: 'Getting a fic', text: 'AO3 asks for a step only you can do. Tap to open it.', needsYou: true });
  });

  it('is gone when everything is finished, with a last word', () => {
    const rows = [row('1', { status: 'added', fic_id: 1, title: 'A', cut: 0, review: 0 }), row('2', { status: 'failed', reason: 'x' })];
    expect(of(rows)).toBeNull();
    expect(doneText(rows)).toBe('1 fic added. 1 could not be added.');
  });
});

it('a queue that only waits for a rest to end shows nothing, and does not say it is finished', () => {
  const rows = [{ key: 'ffnet-1', site: 'ffnet', url: '', decided: null, state: { status: 'waiting', why: 'Later.' } }] as FetchRow[];
  expect(fetchNotice(rows, summarise(rows))).toBeNull();
  expect(doneText(rows)).toBe('');
});

it('a stuck fic does not end the batch while the wanted list still holds others', () => {
  const rows = [{ key: 'ffnet-1', site: 'ffnet', url: '', decided: null, state: { status: 'waiting', why: 'Later.' } }] as FetchRow[];
  expect(fetchNotice(rows, summarise(rows), true)).toMatchObject({ needsYou: false, text: 'The site is resting. It goes on by itself.' });
});
