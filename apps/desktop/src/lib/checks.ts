// Keeping fics current: the page side of a check. The Rust half decides what changed; this file loads each page of a
// check through the site window, hands it back, and turns the answer into words.
import type { CheckReason, CheckResult, CheckStep, DueCheck } from '../api/types';
import { plural } from './format';
import { GONE, loadPage, sleep, slowTimes, TOO_LONG, type FetchDeps, type FicEnd, type FicJob } from './fetcher';

// The reason a check gives up, as the Rust half names it. A site that asks to slow down counts as blocked.
export function checkReasonOf(end: Extract<FicEnd, { end: 'failed' }>): CheckReason {
  if (end.reason === GONE) return 'missing';
  if (end.reason === TOO_LONG) return 'timeout';
  if (end.blocked) return 'blocked';
  return 'check';
}

// What the person reads under the Check button. Plain words; no counts they did not ask for beyond the chapters.
export function checkWords(result: CheckResult | 'failed', added: number, reason?: CheckReason, site = 'the site'): string {
  if (result === 'failed') {
    if (reason === 'missing') return `This fic is not on ${site} any more. Your copy is safe.`;
    return 'The site did not let the check finish. It will be tried again later.';
  }
  switch (result) {
    case 'same':
      return 'No new chapters.';
    case 'added':
      return `${plural(added, 'new chapter', 'new chapters')} added.`;
    case 'filled':
      return 'Missing details were filled in. No chapters were added.';
    case 'asks':
      return 'Chapters you already have were changed. Your copy is kept until you choose.';
    case 'cannot':
      return 'The chapters on the site do not line up with your copy, so nothing was added.';
  }
}

export interface CheckDeps extends FetchDeps {
  // Asked between pages: true when a fic the person added (or a wanted fic) is waiting, so the check pauses.
  yieldNow?: () => boolean;
  checkPage(ficId: number, pageUrl: string, html: string): Promise<CheckStep>;
  checkFailed(ficId: number, reason: CheckReason): Promise<void>;
}

export interface CheckOutcome {
  result: CheckResult;
  added: number;
}

// Runs one check from its first page to its last. Each page is loaded in the site window and handed back; the
// answer says which page comes next and how long to wait first. A failed page ends the check with its reason.
export type CheckRun = CheckOutcome | { failed: CheckReason } | { cancelled: true } | { paused: { url: string } };

export async function runCheck(due: DueCheck, signal: AbortSignal, deps: CheckDeps): Promise<CheckRun> {
  const job: FicJob = { key: `check-${due.fic_id}`, site: due.site, url: due.url, title: due.title };
  let url: string | null = due.url;
  let wait = 0;
  let last: CheckOutcome = { result: 'same', added: 0 };
  while (url) {
    if (wait > 0) await sleep(wait * slowTimes(due.site), signal);
    const loaded = await loadPage(url, job, signal, deps);
    if (!('html' in loaded)) {
      // A cancelled check is not a failed one: nothing is recorded, so it is tried again later.
      if (loaded.end === 'cancelled') return { cancelled: true };
      if (loaded.end !== 'failed') return { cancelled: true };
      const reason = checkReasonOf(loaded);
      await deps.checkFailed(due.fic_id, reason);
      return { failed: reason };
    }
    const step = await deps.checkPage(due.fic_id, loaded.url, loaded.html);
    if (step.done) last = { result: step.done.result, added: step.done.added };
    if (step.done) return last;
    url = step.next_url;
    wait = step.wait_ms;
    // The page just saved stays saved; the check resumes at the next page when the queue comes back to it.
    if (url && deps.yieldNow?.()) return { paused: { url } };
  }
  return last;
}

// Phone and PC pace for checks: the phone waits longer between fics, and a hidden phone runs none.
export const BETWEEN_FICS_MS = { min: 20_000, max: 40_000 };
export function gapAfterCheck(random: number): number {
  return BETWEEN_FICS_MS.min + Math.round(random * (BETWEEN_FICS_MS.max - BETWEEN_FICS_MS.min));
}
