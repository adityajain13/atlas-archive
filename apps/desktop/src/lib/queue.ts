// What the fetch queue does next. Plain data in, one decision out, so the order and the stops can be tested without
// the screen. Order: the person's links (and wanted fics) first, then the summaries, then the checks.
export type Site = 'ao3' | 'ffnet';

export interface QueueCheck {
  site: Site;
  manual: boolean;
  ficId: number;
}

export interface QueueInput {
  // The rows that are waiting, in order. aside: it was tried and got stuck, so every other fic goes before it.
  rows: { site: Site; aside: boolean }[];
  // The wanted list (old PDFs, links from before a restart) may hold a fic that has no row yet.
  moreWanted: boolean;
  // Summaries that may be looked up now, and those behind FF.net's rest.
  summaries: number;
  summariesResting: number;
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
  // Ask the wanted list for its next fic.
  | { kind: 'ask' }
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

export interface SetAside {
  rest: number;
  why: string;
  // The person can get this one going by doing the site's check.
  check: boolean;
}

// What a failed fic means for the queue. A long list must not fail one by one because the site, or the connection, had
// a problem. Such a fic is set aside, its site rests, and then the next fic goes first, so one stuck fic never holds up
// a batch. tries counts this fic's failures since another came in. checks counts the fics in a row, this one included,
// that met the site's human check: the first may be bad luck, but after a second the site means it and rests an hour.
export function afterFailure(f: Failure, tries: number, checks = 1): SetAside | null {
  if (f.gone) return null;
  if (f.blocked) return { rest: REST_MS, why: 'The site asked us to slow down, so it goes on in an hour.', check: false };
  if (f.needed) return { rest: checks > 1 ? REST_MS : SHORT_REST_MS, why: 'The site wants to see a person. Set aside, so the others can go on.', check: true };
  if (f.timedOut && tries < TRIES) return { rest: SHORT_REST_MS, why: 'The site did not answer. It is tried again later.', check: false };
  return null;
}

export function resting(restUntil: Partial<Record<Site, number>>, site: Site, now: number): boolean {
  return (restUntil[site] ?? 0) > now;
}

export function nextJob(s: QueueInput): QueueJob {
  // The first row whose site is not resting. The stuck ones come after every fic that was not tried yet.
  const ready = (aside: boolean) => s.rows.findIndex((r) => r.aside === aside && !resting(s.restUntil, r.site, s.now));
  const row = ready(false);
  if (row >= 0) return { kind: 'row', index: row };
  // Rows waiting behind a rest: the queue waits for the rest to end, then goes on by itself.
  const rowRests = s.rows.map((r) => s.restUntil[r.site] ?? 0).filter((t) => t > s.now);
  if (s.summaries > 0) return { kind: 'summary' };
  if (s.moreWanted) return { kind: 'ask' };
  const stuck = ready(true);
  if (stuck >= 0) return { kind: 'row', index: stuck };
  if (s.summariesResting > 0 && resting(s.restUntil, 'ffnet', s.now)) rowRests.push(s.restUntil.ffnet ?? 0);

  const hiddenBlocked = s.hidden;
  const due = s.checks.findIndex((c) => !resting(s.restUntil, c.site, s.now) && (c.manual || !hiddenBlocked));
  if (due >= 0) {
    const c = s.checks[due];
    if (!c.manual) {
      const wait = s.nextCheckAt - s.now;
      if (wait > 0) return { kind: 'wait', ms: wait };
    }
    return { kind: 'check', index: due };
  }
  // Checks that wait for a rest to end (or for a phone to be shown) come back when the rest ends.
  const restEnds = [...rowRests, ...s.checks.map((c) => s.restUntil[c.site] ?? 0).filter((t) => t > s.now)];
  if (restEnds.length > 0) return { kind: 'wait', ms: Math.min(...restEnds) - s.now };
  return { kind: 'idle' };
}
