import { fetchPace } from '../api';
import { plural } from './format';
import { isAside, isFinished, rowTitle, statusText, type FetchRow, type FetchSummary } from './fetchRows';

// What the phone's notification says while fics are being fetched. Null when nothing is running.
export interface FetchNotice {
  title: string;
  text: string;
  needsYou: boolean;
}

// more: the wanted list still holds fics without a row, so a batch is not over yet.
export function fetchNotice(rows: FetchRow[], summary: FetchSummary, more = false): FetchNotice | null {
  if (summary.running === 0) return null;
  // Every fic left was tried and is stuck: nothing to keep the phone awake for. It goes on when the app is next opened.
  if (!more && rows.every((r) => isFinished(r) || isAside(r))) return null;
  const at = Math.min(summary.finished + 1, rows.length);
  const now = rows.find((r) => r.state.status === 'needs_you') ?? rows.find((r) => r.state.status !== 'waiting' && !isFinished(r));
  const title = rows.length === 1 ? 'Getting a fic' : `Getting ${at} of ${rows.length}`;
  if (!now) return { title, text: rows.some(isAside) ? 'The site is resting. It goes on by itself.' : 'Starting', needsYou: false };
  const needsYou = now.state.status === 'needs_you';
  const text = needsYou
    ? `${now.site === 'ao3' ? 'AO3' : 'FF.net'} asks for a step only you can do. Tap to open it.`
    : `${rowTitle(now)}: ${statusText(now, fetchPace())}`;
  return { title, text, needsYou };
}

// The last word, once everything is finished.
export function doneText(rows: FetchRow[]): string {
  if (rows.some((r) => !isFinished(r))) return '';
  const count = (...s: string[]) => rows.filter((r) => s.includes(r.state.status)).length;
  const added = count('added');
  const failed = count('failed');
  const have = count('already', 'newer');
  const parts = [];
  if (added > 0) parts.push(`${plural(added, 'fic', 'fics')} added.`);
  if (have > 0) parts.push(`${have} already in your library.`);
  if (failed > 0) parts.push(`${failed} could not be added.`);
  return parts.join(' ');
}
