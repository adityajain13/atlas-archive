import { describe, expect, it } from 'vitest';
import { afterFailure, nextJob, REST_MS, SHORT_REST_MS, type QueueInput } from './queue';

const NOW = 1_000_000;
const base: QueueInput = { rowSites: [], summaries: 0, checks: [], now: NOW, nextCheckAt: 0, hidden: false, restUntil: {} };
const check = (site: 'ao3' | 'ffnet', id: number, manual = false) => ({ site, manual, ficId: id });

describe('queue order', () => {
  it('runs the person\'s links before summaries, and summaries before checks', () => {
    expect(nextJob({ ...base, rowSites: ['ffnet'], summaries: 1, checks: [check('ao3', 1)] })).toEqual({ kind: 'row', index: 0 });
    expect(nextJob({ ...base, summaries: 1, checks: [check('ao3', 1)] })).toEqual({ kind: 'summary' });
    expect(nextJob({ ...base, checks: [check('ao3', 1)] })).toEqual({ kind: 'check', index: 0 });
  });

  it('keeps the rows in their order and takes the first one', () => {
    expect(nextJob({ ...base, rowSites: ['ao3', 'ffnet'] })).toEqual({ kind: 'row', index: 0 });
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
    expect(nextJob({ ...base, hidden: true, rowSites: ['ffnet'], checks: [check('ao3', 1)] })).toEqual({ kind: 'row', index: 0 });
    expect(nextJob({ ...base, hidden: true, checks: [check('ao3', 1, true)] })).toEqual({ kind: 'check', index: 0 });
  });

  it('a site that slows down rests while the other site goes on', () => {
    const restUntil = { ffnet: NOW + REST_MS };
    expect(nextJob({ ...base, rowSites: ['ffnet', 'ao3'], restUntil })).toEqual({ kind: 'row', index: 1 });
    expect(nextJob({ ...base, checks: [check('ffnet', 1), check('ao3', 2)], restUntil, nextCheckAt: 0 })).toEqual({ kind: 'check', index: 1 });
  });

  it('when every waiting fic is behind a rest, it waits for the rest to end and then goes on by itself', () => {
    const restUntil = { ffnet: NOW + REST_MS };
    expect(nextJob({ ...base, rowSites: ['ffnet'], restUntil })).toEqual({ kind: 'wait', ms: REST_MS });
    expect(nextJob({ ...base, rowSites: ['ffnet'], restUntil: { ffnet: NOW } })).toEqual({ kind: 'row', index: 0 });
  });
});

describe('afterFailure', () => {
  const ok = { gone: false, blocked: false, needed: false, timedOut: false };
  it('keeps a fic waiting when the site or the connection is the problem', () => {
    expect(afterFailure({ ...ok, blocked: true }, 9)?.rest).toBe(REST_MS);
    expect(afterFailure({ ...ok, needed: true, timedOut: true }, 9)?.rest).toBe(REST_MS);
    expect(afterFailure({ ...ok, timedOut: true }, 1)?.rest).toBe(SHORT_REST_MS);
  });
  it('lets go of a fic that is gone, cannot be read, or never answers', () => {
    expect(afterFailure({ ...ok, gone: true, timedOut: true }, 1)).toBeNull();
    expect(afterFailure(ok, 1)).toBeNull();
    expect(afterFailure({ ...ok, timedOut: true }, 3)).toBeNull();
  });
});
