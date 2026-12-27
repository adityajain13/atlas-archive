import { describe, expect, it } from 'vitest';
import { codeDigits, codeGroups, isNotFound, relativeAgo, resultWords, syncNeedsLook } from './sync';
import { askLocalNetwork } from './localNetwork';

const NOW = Date.UTC(2026, 11, 26, 12, 0, 0);
const ago = (ms: number) => new Date(NOW - ms).toISOString();

describe('sync wording', () => {
  it('says how long ago in plain words', () => {
    expect(relativeAgo(ago(20_000), NOW)).toBe('just now');
    expect(relativeAgo(ago(60_000), NOW)).toBe('1 minute ago');
    expect(relativeAgo(ago(2 * 60_000), NOW)).toBe('2 minutes ago');
    expect(relativeAgo(ago(3 * 3_600_000), NOW)).toBe('3 hours ago');
    expect(relativeAgo(ago(2 * 86_400_000), NOW)).toBe('2 days ago');
    expect(relativeAgo(ago(30 * 86_400_000), NOW)).toBe('Nov 26, 2026');
  });

  it('says what moved, in fics, and says so when nothing did', () => {
    expect(resultWords({ fics_in: 3, fics_out: 1, changes_in: 0, changes_out: 0 })).toBe('3 fics came in, 1 fic went out.');
    expect(resultWords({ fics_in: 1, fics_out: 0, changes_in: 0, changes_out: 0 })).toBe('1 fic came in.');
    expect(resultWords({ fics_in: 0, fics_out: 0, changes_in: 2, changes_out: 0 })).toBe('2 changes came in.');
    expect(resultWords({ fics_in: 0, fics_out: 0, changes_in: 0, changes_out: 0 })).toBe('Already up to date.');
    expect(resultWords(null)).toBe('');
  });

  it('splits a code into two groups and reads it as digits', () => {
    expect(codeGroups('482913')).toBe('482 913');
    expect(codeDigits('482913')).toBe('4 8 2 9 1 3');
  });

  it('does not count "not found" as an error on the Library page', () => {
    const base = { role: 'phone' as const, device_name: 'x', peers: [], asks: [], pairing: null, listening: false, start_with_windows: false };
    const notFound = 'Your PC was not found. Is it on, on the same Wi-Fi, and is Fanfiction Archive running?';
    expect(isNotFound(notFound)).toBe(true);
    expect(syncNeedsLook({ ...base, activity: { kind: 'error', done: 0, total: 0, message: notFound } })).toBe(false);
    expect(syncNeedsLook({ ...base, activity: { kind: 'error', done: 0, total: 0, message: 'Sync stopped.' } })).toBe(true);
  });

  it('carries on without a local network question outside the Android shell', async () => {
    expect(await askLocalNetwork()).toBe(true);
  });
});
