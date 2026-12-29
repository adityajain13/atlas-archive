import type { LinkView } from '../api/types';
import { formatNumber, plural } from './format';
import { secondsLeft, type Pace } from './fetcher';

// The rows of the Add fics sheet for pasted links. Plain data and plain words; the context moves rows between states.
export type RowState =
  // why: it was tried and set aside, and this says so. check: the site's human check is what stopped it.
  | { status: 'waiting'; why?: string; check?: boolean }
  | { status: 'working'; done: number; total: number | null; title: string | null }
  | { status: 'needs_you' }
  | { status: 'adding' }
  | { status: 'added'; fic_id: number; title: string; cut: number; review: number }
  | { status: 'already'; fic_id: number; title: string; removed: boolean }
  | { status: 'newer'; token: string; fic_id: number; title: string; old_chapters: number; new_chapters: number }
  // gone: the site does not have it any more. pdfFic: the fic that was made from the person's PDF instead.
  | { status: 'failed'; reason: string; gone?: boolean; pdfFic?: number }
  | { status: 'cancelled' };

export interface FetchRow {
  key: string;
  site: 'ao3' | 'ffnet';
  url: string;
  // Set once the person has chosen for a newer copy: the row then says what was kept.
  decided: 'new' | 'mine' | null;
  state: RowState;
  // Just asked for by the person, so a check on the site may come to the front. One from the long list only says
  // "Needs you" and never covers what they are doing.
  mine?: boolean;
}

export function newRow(link: LinkView): FetchRow {
  if (link.known) {
    return {
      key: link.key,
      site: link.site,
      url: link.url,
      decided: null,
      state: { status: 'already', fic_id: link.known.fic_id, title: link.known.title, removed: link.known.removed },
    };
  }
  return { key: link.key, site: link.site, url: link.url, decided: null, mine: true, state: { status: 'waiting' } };
}

// The short address shown until a title is known: "AO3 work 123" or "FF.net story 456".
export function shortAddress(row: Pick<FetchRow, 'key' | 'site'>): string {
  const id = row.key.slice(row.key.indexOf('-') + 1);
  return row.site === 'ao3' ? `AO3 work ${id}` : `FF.net story ${id}`;
}

export function rowTitle(row: FetchRow): string {
  const s = row.state;
  if (s.status === 'working' && s.title) return s.title;
  if (s.status === 'already' || s.status === 'newer' || s.status === 'added') return s.title;
  return shortAddress(row);
}

// "about 5 minutes left", "about 1 minute left", "less than a minute left". Nearest minute, never zero.
export function timeLeftText(seconds: number): string {
  if (seconds < 60) return 'less than a minute left';
  const minutes = Math.max(1, Math.round(seconds / 60));
  return `about ${plural(minutes, 'minute')} left`;
}

// The line under the title, in words. A status has its name; the colour is never the only signal.
export function statusText(row: FetchRow, pace: Pace): string {
  const s = row.state;
  switch (s.status) {
    case 'waiting':
      return s.why ? `Waiting. ${s.why}` : 'Waiting';
    case 'working': {
      if (s.total === null || s.total === 1 || row.site === 'ao3') return 'Loading the page';
      const chapter = Math.min(s.done + 1, s.total);
      const left = secondsLeft(s, pace);
      const tail = left === null ? '' : `, ${timeLeftText(left)}`;
      return `Chapter ${formatNumber(chapter)} of ${formatNumber(s.total)}${tail}`;
    }
    case 'needs_you':
      return 'Needs you. Finish what the site asks on its page.';
    case 'adding':
      return 'Adding to your library';
    case 'added':
      return `Added. ${plural(s.cut, 'note')} cut, ${plural(s.review, 'part', 'parts')} to review.`;
    case 'already':
      return s.removed ? 'Already here, marked removed.' : 'Already in your library.';
    case 'newer':
      if (row.decided === 'new') return 'Using the new copy.';
      if (row.decided === 'mine') return 'Keeping your copy.';
      return `Your copy has ${plural(s.old_chapters, 'chapter')}. The new copy has ${plural(s.new_chapters, 'chapter')}.`;
    case 'failed':
      return `Not added. ${s.reason}`;
    case 'cancelled':
      return 'Cancelled.';
  }
}

// A fic that got stuck and waits behind the others.
export function isAside(row: FetchRow): boolean {
  return row.state.status === 'waiting' && row.state.why !== undefined;
}

export function isRunning(row: FetchRow): boolean {
  const s = row.state.status;
  return s === 'waiting' || s === 'working' || s === 'needs_you' || s === 'adding';
}

// Rows that are done with: they can be cleared from the list.
export function isFinished(row: FetchRow): boolean {
  return !isRunning(row) && !(row.state.status === 'newer' && row.decided === null);
}

// A site that asked us to slow down: its fics still waiting are not tried now. They fail with the same reason, so the
// person can try them again later. Other sites are left as they are.
export function failWaitingOnSite(rows: FetchRow[], site: FetchRow['site'], reason: string): FetchRow[] {
  return rows.map((r) => (r.site === site && r.state.status === 'waiting' ? { ...r, state: { status: 'failed', reason } } : r));
}

export interface FetchSummary {
  running: number;
  finished: number;
  needsYou: boolean;
}

export function summarise(rows: FetchRow[]): FetchSummary {
  const running = rows.filter(isRunning).length;
  return {
    running,
    finished: rows.length - running,
    needsYou: rows.some((r) => r.state.status === 'needs_you' || (r.state.status === 'waiting' && r.state.check === true)),
  };
}

// "Getting 14 of 330": the place in this session's queue, and its size. Total = finished this session, plus the rows
// running now, plus the wanted entries still waiting (an entry whose row is already running counts once, as running).
export function gettingCount(rows: FetchRow[], waiting: { key: string }[]): { done: number; total: number } {
  const active = new Set<RowState['status']>(['working', 'adding', 'needs_you']);
  const finished = rows.filter(isFinished).length;
  const running = rows.filter((r) => active.has(r.state.status)).length;
  const pending = waiting.filter((w) => !rows.some((r) => r.key === w.key && active.has(r.state.status))).length;
  return { done: Math.min(finished + 1, finished + running + pending), total: finished + running + pending };
}
