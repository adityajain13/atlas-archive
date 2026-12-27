// Plain helpers for the sync screen, the Library link and the phone's pacing.
import type { SyncPeer, SyncResult, SyncState } from '../api/types';
import { formatDate, plural } from './format';

// The sentence the backend gives when the phone cannot reach the PC. On the Library page it is not an error.
export const PC_NOT_FOUND = 'Your PC was not found. Is it on, on the same Wi-Fi, and is Fanfiction Archive running?';

export function isNotFound(message: string | null | undefined): boolean {
  return !!message && message.startsWith('Your PC was not found');
}

// "just now", "2 minutes ago", "3 hours ago", then the date for anything older than a week.
export function relativeAgo(iso: string, now: number): string {
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return '';
  const minutes = Math.floor((now - then) / 60_000);
  if (minutes < 1) return 'just now';
  if (minutes < 60) return `${plural(minutes, 'minute')} ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${plural(hours, 'hour')} ago`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${plural(days, 'day')} ago`;
  return formatDate(iso);
}

export function lastSyncedText(peer: SyncPeer, now: number): string {
  if (!peer.last_sync) return 'Not synced yet';
  return `Last synced ${relativeAgo(peer.last_sync, now)}`;
}

// "3 fics came in, 1 went out". Falls back to changes when no fic moved, and says so when nothing did.
export function resultWords(r: SyncResult | null): string {
  if (!r) return '';
  const parts: string[] = [];
  if (r.fics_in > 0) parts.push(`${plural(r.fics_in, 'fic', 'fics')} came in`);
  if (r.fics_out > 0) parts.push(`${plural(r.fics_out, 'fic', 'fics')} went out`);
  if (parts.length === 0) {
    if (r.changes_in > 0) parts.push(`${plural(r.changes_in, 'change', 'changes')} came in`);
    if (r.changes_out > 0) parts.push(`${plural(r.changes_out, 'change', 'changes')} went out`);
  }
  if (parts.length === 0) return 'Already up to date.';
  return `${parts.join(', ')}.`;
}

// The six digits of a code, for the aria label: "4 8 2 9 1 3".
export function codeDigits(code: string): string {
  return code.replace(/\D/g, '').split('').join(' ');
}

// Two groups of three: "482 913".
export function codeGroups(code: string): string {
  const d = code.replace(/\D/g, '');
  return `${d.slice(0, 3)} ${d.slice(3, 6)}`;
}

// Whether the Library page should show an error for this state. "Not found" is not an error there.
export function syncNeedsLook(state: SyncState): boolean {
  if (state.activity.kind !== 'error') return false;
  return !isNotFound(state.activity.message);
}
