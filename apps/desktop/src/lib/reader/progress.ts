// Progress through a fic by words, and the words left in a chapter. Reading speed is 240 words a minute.
import type { Spot } from '../../api/types';

export const WORDS_PER_MINUTE = 240;

export interface Offsets {
  before: number[]; // words before each chapter
  total: number;
  words: number[];
}

export function offsetsOf(words: number[]): Offsets {
  const before: number[] = [];
  let sum = 0;
  for (const w of words) {
    before.push(sum);
    sum += w;
  }
  return { before, total: sum, words };
}

// The share of the fic read, 0 to 1, for a place that is `fraction` of the way through its chapter.
export function shareAt(o: Offsets, chapter: number, fraction: number): number {
  if (o.total <= 0) return 0;
  const at = (o.before[chapter] ?? 0) + (o.words[chapter] ?? 0) * clamp01(fraction);
  return clamp01(at / o.total);
}

// Whole percent for the bars. 100 only at the end, so the last screen of a fic that is not on it is never 100.
export function percentOf(share: number, atEnd: boolean): number {
  if (atEnd) return 100;
  return Math.min(99, Math.floor(share * 100));
}

// The slider's place: which chapter, and how far through it.
export function placeAtShare(o: Offsets, share: number): { chapter: number; fraction: number } {
  const target = clamp01(share) * o.total;
  let chapter = 0;
  for (let c = 0; c < o.words.length; c += 1) {
    if (o.before[c] <= target) chapter = c;
  }
  const w = o.words[chapter] || 1;
  return { chapter, fraction: clamp01((target - o.before[chapter]) / w) };
}

export function minutesLeft(chapterWords: number, fraction: number): number {
  return Math.round((chapterWords * (1 - clamp01(fraction))) / WORDS_PER_MINUTE);
}

export function leftText(chapterWords: number, fraction: number): string {
  const m = minutesLeft(chapterWords, fraction);
  if (m < 1) return 'less than a minute left in chapter';
  return `about ${m} min left in chapter`;
}

// Order of two spots in the fic.
export function compareSpots(a: Spot, b: Spot): number {
  if (a.chapter !== b.chapter) return a.chapter - b.chapter;
  return a.block - b.block;
}

// Whether a spot falls between the first and last block on the screen (both included).
export function spotOnScreen(spot: Spot, first: Spot, last: Spot): boolean {
  return compareSpots(spot, first) >= 0 && compareSpots(spot, last) <= 0;
}

function clamp01(v: number): number {
  return Number.isFinite(v) ? Math.min(1, Math.max(0, v)) : 0;
}
