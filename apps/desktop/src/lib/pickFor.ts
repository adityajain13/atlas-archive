import type { FicSummary } from '../api/types';
import { lengthBucket, type LengthBucket } from './filters';
import { membersOf, seriesKey } from './series';

export interface PickWish {
  lengths: LengthBucket[];
  fandoms: string[]; // ids, as text
  unread: boolean; // only fics that are To read
}

export function pickFrom(fics: FicSummary[], wish: PickWish): FicSummary[] {
  return fics.filter(
    (f) =>
      !f.removed &&
      (!wish.unread || f.reading_status === 'to_read') &&
      (wish.lengths.length === 0 || wish.lengths.includes(lengthBucket(f.words))) &&
      (wish.fandoms.length === 0 || f.fandoms.some((x) => wish.fandoms.includes(String(x.id)))),
  );
}

// One of them by chance, not one of those shown before while there are others. A later part of a series gives way to the
// first part that is still unread.
export function pickOne(fics: FicSummary[], wish: PickWish, shown: ReadonlySet<number>, chance: () => number = Math.random): FicSummary | null {
  const all = pickFrom(fics, wish);
  const fresh = all.filter((f) => !shown.has(f.id));
  const from = fresh.length > 0 ? fresh : all;
  const f = from[Math.min(from.length - 1, Math.floor(chance() * from.length))];
  if (!f) return null;
  if (!wish.unread || !f.series[0]) return f;
  return membersOf(fics, seriesKey(f.series[0])).find((m) => m.reading_status === 'to_read') ?? f;
}
