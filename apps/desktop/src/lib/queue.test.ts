import { describe, expect, it } from 'vitest';
import { afterFailure, nextJob, REST_MS, SHORT_REST_MS, type QueueInput, type Site } from './queue';

const NOW = 1_000_000;
const fresh = (site: Site) => ({ site, aside: false });
const stuck = (site: Site) => ({ site, aside: true });
const base: QueueInput = { rows: [], moreWanted: false, summaries: 0, summariesResting: 0, checks: [], now: NOW, nextCheckAt: 0, hidden: false, restUntil: {} };
const check = (site: 'ao3' | 'ffnet', id: number, manual = false) => ({ site, manual, ficId: id });

describe('queue order', () => {
  it('runs the person\'s links before summaries, and summaries before checks', () => {
    expect(nextJob({ ...base, rows: [fresh('ffnet')], summaries: 1, checks: [check('ao3', 1)] })).toEqual({ kind: 'row', index: 0 });
    expect(nextJob({ ...base, summaries: 1, checks: [check('ao3', 1)] })).toEqual({ kind: 'summary' });
    expect(nextJob({ ...base, checks: [check('ao3', 1)] })).toEqual({ kind: 'check', index: 0 });
  });

  it('keeps the rows in their order and takes the first one', () => {
    expect(nextJob({ ...base, rows: [fresh('ao3'), fresh('ffnet')] })).toEqual({ kind: 'row', index: 0 });
  });

  it('is idle when nothing is waiting', () => {
    expect(nextJob(base)).toEqual({ kind: 'idle' });
  });
});

describe('queue stopping and resting', () => {
  it('waits the gap between two automatic checks', () => {
    expect(nextJob({ ...base, checks: [check('ao3', 1)], nextCheckAt: NOW + 25_000 })).toEqual({ kind: 'wait', ms: 25_000 });
  });

  it('runs a manual check at once, even in the gap', () => {
    expect(nextJob({ ...base, checks: [check('ao3', 1, true)], nextCheckAt: NOW + 25_000 })).toEqual({ kind: 'check', index: 0 });
  });

  it('a hidden phone runs no automatic checks, but still runs the person\'s fics', () => {
    expect(nextJob({ ...base, hidden: true, checks: [check('ao3', 1)] })).toEqual({ kind: 'idle' });
    expect(nextJob({ ...base, hidden: true, rows: [fresh('ffnet')], checks: [check('ao3', 1)] })).toEqual({ kind: 'row', index: 0 });
    expect(nextJob({ ...base, hidden: true, checks: [check('ao3', 1, true)] })).toEqual({ kind: 'check', index: 0 });
  });

  it('a site that slows down rests while the other site goes on', () => {
    const restUntil = { ffnet: NOW + REST_MS };
    expect(nextJob({ ...base, rows: [fresh('ffnet'), fresh('ao3')], restUntil })).toEqual({ kind: 'row', index: 1 });
    expect(nextJob({ ...base, checks: [check('ffnet', 1), check('ao3', 2)], restUntil, nextCheckAt: 0 })).toEqual({ kind: 'check', index: 1 });
  });

  it('when every waiting fic is behind a rest, it waits for the rest to end and then goes on by itself', () => {
    const restUntil = { ffnet: NOW + REST_MS };
    expect(nextJob({ ...base, rows: [fresh('ffnet')], restUntil })).toEqual({ kind: 'wait', ms: REST_MS });
    expect(nextJob({ ...base, rows: [fresh('ffnet')], restUntil: { ffnet: NOW } })).toEqual({ kind: 'row', index: 0 });
  });
});

describe('a stuck fic never holds up a batch', () => {
  it('comes after every fic that was not tried, also those still in the wanted list', () => {
    expect(nextJob({ ...base, rows: [stuck('ffnet'), fresh('ffnet')] })).toEqual({ kind: 'row', index: 1 });
    expect(nextJob({ ...base, rows: [stuck('ffnet')], moreWanted: true })).toEqual({ kind: 'ask' });
    expect(nextJob({ ...base, rows: [stuck('ffnet')] })).toEqual({ kind: 'row', index: 0 });
  });

  it('looks for a fic from the other site while one site rests', () => {
    const restUntil = { ffnet: NOW + REST_MS };
    expect(nextJob({ ...base, rows: [stuck('ffnet')], moreWanted: true, restUntil })).toEqual({ kind: 'ask' });
    expect(nextJob({ ...base, rows: [stuck('ffnet')], restUntil })).toEqual({ kind: 'wait', ms: REST_MS });
  });

  it('comes back for summaries that waited behind the rest', () => {
    expect(nextJob({ ...base, summariesResting: 2, restUntil: { ffnet: NOW + 5 } })).toEqual({ kind: 'wait', ms: 5 });
  });
});

describe('afterFailure', () => {
  const ok = { gone: false, blocked: false, needed: false, timedOut: false };
  it('keeps a fic waiting when the site or the connection is the problem', () => {
    expect(afterFailure({ ...ok, blocked: true }, 9)?.rest).toBe(REST_MS);
    // One check may be bad luck. A second fic in a row that meets it means the site.
    expect(afterFailure({ ...ok, needed: true, timedOut: true }, 9, 1)).toMatchObject({ rest: SHORT_REST_MS, check: true });
    expect(afterFailure({ ...ok, needed: true, timedOut: true }, 9, 2)).toMatchObject({ rest: REST_MS, check: true });
    expect(afterFailure({ ...ok, timedOut: true }, 1)?.rest).toBe(SHORT_REST_MS);
  });
  it('lets go of a fic that is gone, cannot be read, or never answers', () => {
    expect(afterFailure({ ...ok, gone: true, timedOut: true }, 1)).toBeNull();
    expect(afterFailure(ok, 1)).toBeNull();
    expect(afterFailure({ ...ok, timedOut: true }, 3)).toBeNull();
  });
});
