// What the fetch queue does next. Plain data in, one decision out, so the order and the stops can be tested without
// the screen. Order: the person's links (and wanted fics) first, then the summaries, then the checks.
export type Site = 'ao3' | 'ffnet';

export interface QueueCheck {
  site: Site;
  manual: boolean;
  ficId: number;
}

export interface QueueInput {
  // Sites of the rows that are waiting, in order.
  rowSites: Site[];
  summaries: number;
  checks: QueueCheck[];
  now: number;
  // Earliest time the next automatic check may start (the gap between two fics).
  nextCheckAt: number;
  // True on a phone that is out of sight: automatic checks stop, the person's own fics do not.
  hidden: boolean;
  // Sites that asked to slow down, and the time each one's rest ends.
  restUntil: Partial<Record<Site, number>>;
}

export type QueueJob =
  | { kind: 'row'; index: number }
  | { kind: 'summary' }
  | { kind: 'check'; index: number }
  | { kind: 'wait'; ms: number }
  | { kind: 'idle' };

export const REST_MS = 60 * 60 * 1000;
// A site that did not answer may be back soon: the PC lost its connection, or the site had a bad minute.
export const SHORT_REST_MS = 5 * 60 * 1000;
// A fic that keeps failing while others come in has a problem of its own.
const TRIES = 3;

export interface Failure {
  gone: boolean;
  blocked: boolean;
  needed: boolean;
  timedOut: boolean;
}

// What a failed fic means for the queue. A long list must not fail one by one because the site, or the connection, had
// a problem: such a fic keeps its place and its site rests. tries counts this fic's failures since another came in.
export function afterFailure(f: Failure, tries: number): { rest: number; why: string } | null {
  if (f.gone) return null;
  if (f.blocked) return { rest: REST_MS, why: 'The site asked us to slow down, so it goes on in an hour.' };
  if (f.needed) return { rest: REST_MS, why: 'The site wanted to see a person. It asks again in an hour.' };
  if (f.timedOut && tries < TRIES) return { rest: SHORT_REST_MS, why: 'The site did not answer. It tries again in 5 minutes.' };
  return null;
}

export function resting(restUntil: Partial<Record<Site, number>>, site: Site, now: number): boolean {
  return (restUntil[site] ?? 0) > now;
}

export function nextJob(s: QueueInput): QueueJob {
  // The first row whose site is not resting.
  const row = s.rowSites.findIndex((site) => !resting(s.restUntil, site, s.now));
  if (row >= 0) return { kind: 'row', index: row };
  // Rows waiting behind a rest: the queue waits for the rest to end, then goes on by itself.
  const rowRests = s.rowSites.map((site) => s.restUntil[site] ?? 0).filter((t) => t > s.now);
  if (s.summaries > 0) return { kind: 'summary' };

  const hiddenBlocked = s.hidden;
  const ready = s.checks.findIndex((c) => !resting(s.restUntil, c.site, s.now) && (c.manual || !hiddenBlocked));
  if (ready >= 0) {
    const c = s.checks[ready];
    if (!c.manual) {
      const wait = s.nextCheckAt - s.now;
      if (wait > 0) return { kind: 'wait', ms: wait };
    }
    return { kind: 'check', index: ready };
  }
  // Checks that wait for a rest to end (or for a phone to be shown) come back when the rest ends.
  const restEnds = [...rowRests, ...s.checks.map((c) => s.restUntil[c.site] ?? 0).filter((t) => t > s.now)];
  if (restEnds.length > 0) return { kind: 'wait', ms: Math.min(...restEnds) - s.now };
  return { kind: 'idle' };
}
