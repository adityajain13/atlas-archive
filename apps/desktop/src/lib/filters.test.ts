import { describe, expect, it } from 'vitest';
import { applyFilters, lengthBucket, siteOfLink, pairingsIn, parseFilters, serializeFilters, hasActiveFilter } from './filters';
import { FIXTURE_FICS } from './fixtures';
import type { FicSummary } from '../api/types';

const params = (q: string) => new URLSearchParams(q);

describe('URL filters', () => {
  it('reads every filter from the address', () => {
    const f = parseFilters(params('q=tide&fandom=1&pairing=none&reading=read&length=over200&story=finished&site=ao3&removed=1&sort=words&dir=desc'));
    expect(f).toMatchObject({ q: 'tide', fandom: ['1'], pairing: ['none'], reading: ['read'], length: ['over200'], story: ['finished'], site: ['ao3'], removed: true, sort: 'words', dir: 'desc' });
  });

  it('ignores values it does not know', () => {
    const f = parseFilters(params('reading=bogus&length=huge&story=maybe&site=gopher&sort=colour&dir=sideways'));
    expect(f.reading).toEqual([]);
    expect(f.length).toEqual([]);
    expect(f.story).toEqual([]);
    expect(f.site).toEqual([]);
    expect(f.sort).toBe('title');
    expect(f.dir).toBe('asc');
  });

  it('writes only what differs from the defaults, so a plain list has a plain address', () => {
    expect(serializeFilters(parseFilters(params('')))).toBeTruthy();
    expect(serializeFilters(parseFilters(params('')))).toHaveProperty('size', 0);
    const written = serializeFilters(parseFilters(params('sort=words&dir=desc&fandom=3')));
    expect(written.get('sort')).toBe('words');
    expect(written.get('dir')).toBe('desc');
    expect(written.get('fandom')).toBe('3');
  });

  it('round-trips through the address', () => {
    const input = 'q=lantern&pairing=Ines+%2F+Marlow&reading=to_read&length=50to100&removed=1&sort=author&dir=desc';
    const once = serializeFilters(parseFilters(params(input)));
    expect(serializeFilters(parseFilters(once))).toEqual(once);
    expect(parseFilters(once).pairing).toEqual(['Ines / Marlow']);
  });

  it('reports whether any filter is on', () => {
    expect(hasActiveFilter(parseFilters(params('sort=words')))).toBe(false);
    expect(hasActiveFilter(parseFilters(params('site=ao3')))).toBe(true);
  });
});

describe('applying filters', () => {
  const run = (q: string) => applyFilters(FIXTURE_FICS, parseFilters(params(q))).map((f) => f.id);

  it('hides removed fics unless Removed is on', () => {
    expect(run('')).not.toContain(8);
    expect(run('removed=1')).toEqual([8]);
  });

  it('filters by fandom id, including crossovers', () => {
    expect(run('fandom=3')).toEqual(expect.arrayContaining([3, 4]));
    expect(run('fandom=4')).toEqual([4]);
  });

  it('filters by pairing, and "none" means no pairing', () => {
    expect(run('pairing=none').every((id) => FIXTURE_FICS.find((f) => f.id === id)!.pairing === null)).toBe(true);
    expect(run('pairing=Sol%20%2F%20Tobias').sort()).toEqual([5, 6]);
  });

  it('filters by reading status, site and finished or not', () => {
    expect(run('reading=read').sort()).toEqual([3, 7, 9]);
    expect(run('site=ffnet')).toEqual([4]);
    expect(run('story=finished').every((id) => FIXTURE_FICS.find((f) => f.id === id)!.fic_status === 'finished')).toBe(true);
    expect(run('story=ongoing').every((id) => FIXTURE_FICS.find((f) => f.id === id)!.fic_status === 'ongoing')).toBe(true);
  });

  it('several choices in one filter each let fics in, and the filters still narrow each other', () => {
    expect(run('reading=read&reading=reading').sort()).toEqual([...run('reading=read'), ...run('reading=reading')].sort());
    expect(run('fandom=3&fandom=2').sort()).toEqual([...new Set([...run('fandom=3'), ...run('fandom=2')])].sort());
    expect(run('pairing=none&pairing=Sol%20%2F%20Tobias&site=ao3')).not.toContain(5);
    expect(serializeFilters(parseFilters(params('site=ffnet&site=ao3&site=ao3'))).toString()).toBe('site=ao3&site=ffnet');
  });

  it('knows the site of a story link', () => {
    expect(siteOfLink('https://archiveofourown.org/works/12/chapters/3')).toBe('ao3');
    expect(siteOfLink(' m.fanfiction.net/s/45/1/A-Story ')).toBe('ffnet');
    expect(siteOfLink('https://www.fanfiction.net/u/45')).toBeNull();
    expect(siteOfLink('https://example.com/works/12')).toBeNull();
  });

  it('filters by length buckets with the stated edges', () => {
    const edges = [[0, 'under1'], [999, 'under1'], [1_000, '1to5'], [4_999, '1to5'], [5_000, '5to10'], [9_999, '5to10'], [10_000, '10to25'], [24_999, '10to25'], [25_000, '25to50'], [49_999, '25to50'], [50_000, '50to100'], [99_999, '50to100'], [100_000, '100to200'], [199_999, '100to200'], [200_000, 'over200']] as const;
    for (const [words, bucket] of edges) expect(lengthBucket(words), String(words)).toBe(bucket);
    expect(run('length=over200')).toEqual([5]);
    expect(run('length=50to100').sort()).toEqual([4, 6, 9]);
  });

  it('searches with the URL search', () => {
    expect(run('q=ANGSTROM')).toEqual([9]);
    // "lantern" matches a title, an author and a fandom; the words sort puts the largest first.
    expect(run('q=lantern&sort=words&dir=desc')).toEqual([3, 6, 2]);
    expect(run('q=lantern+tidewatch')).toEqual([]);
  });

  it('sorts as the URL asks', () => {
    expect(run('sort=words&dir=desc')[0]).toBe(5);
    expect(run('sort=words&dir=asc')[0]).toBe(2);
  });
});

describe('performance with a large library', () => {
  it('filters and sorts 2,000 fics well inside a frame budget', () => {
    const big: FicSummary[] = Array.from({ length: 2000 }, (_, i) => ({
      ...FIXTURE_FICS[i % FIXTURE_FICS.length],
      id: i + 1,
      title: `${FIXTURE_FICS[i % FIXTURE_FICS.length].title} ${i}`,
      words: 1000 + ((i * 7919) % 300_000),
    }));
    const f = parseFilters(params('q=the&sort=words&dir=desc&site=ao3'));
    const started = performance.now();
    for (let i = 0; i < 20; i++) applyFilters(big, f);
    const perRun = (performance.now() - started) / 20;
    // A keystroke re-filters the list; 2,000 fics should take a few milliseconds, far under one 60fps frame.
    expect(perRun).toBeLessThan(50);
  });
});

it('the pairings to choose from are those of the chosen fandom', () => {
  const [some] = FIXTURE_FICS.filter((f) => f.pairing && f.fandoms.length > 0);
  const id = String(some.fandoms[0].id);
  const inIt = pairingsIn(FIXTURE_FICS, [id]);
  expect(inIt).toContain(some.pairing);
  expect(inIt.length).toBeLessThan(pairingsIn(FIXTURE_FICS, []).length);
  for (const p of inIt) expect(applyFilters(FIXTURE_FICS, parseFilters(params(`fandom=${id}&pairing=${encodeURIComponent(p)}`))).length).toBeGreaterThan(0);
});
