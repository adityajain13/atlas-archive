import type { FicSummary, SeriesPart } from '../api/types';

const LINK = /https?:\/\/(?:www\.|m\.)?archiveofourown\.org\/series\/(\d{1,20})(?!\d)/gi;

// The AO3 numbers of the series linked in some text, each once.
export function seriesIn(text: string): string[] {
  return [...new Set([...text.matchAll(LINK)].map((m) => m[1]))];
}

export function seriesUrl(number: string): string {
  return `https://archiveofourown.org/series/${number}`;
}

// Two entries are one series by AO3's number. One the person typed goes by its name.
export function seriesKey(s: SeriesPart): string {
  return s.number ?? `:${s.name.toLowerCase()}`;
}

const partOf = (fic: FicSummary, key: string) => fic.series.find((s) => seriesKey(s) === key)?.part ?? 0;

// The fics of a series that are in the library, in order.
export function membersOf(fics: FicSummary[], key: string): FicSummary[] {
  return fics.filter((f) => !f.removed && f.series.some((s) => seriesKey(s) === key)).sort((a, b) => partOf(a, key) - partOf(b, key) || a.id - b.id);
}

// The next fic in the library after this one, and in which series. A part that is missing is passed over, and said.
export function nextInSeries(fics: FicSummary[], id: number): { fic: FicSummary; series: SeriesPart; missing: boolean } | null {
  const fic = fics.find((f) => f.id === id);
  for (const s of fic?.series ?? []) {
    const key = seriesKey(s);
    const next = membersOf(fics, key).find((f) => partOf(f, key) > s.part);
    const series = next?.series.find((x) => seriesKey(x) === key);
    if (next && series) return { fic: next, series, missing: series.part > s.part + 1 };
  }
  return null;
}

// Puts the parts of a series next to each other, in order, where the first of them stands in the list.
export function keepSeries(list: FicSummary[]): FicSummary[] {
  const groups = new Map<string, FicSummary[]>();
  for (const f of list) {
    const key = f.series[0] && seriesKey(f.series[0]);
    if (key) groups.set(key, [...(groups.get(key) ?? []), f]);
  }
  const placed = new Set<string>();
  return list.flatMap((f) => {
    const key = f.series[0] && seriesKey(f.series[0]);
    if (!key) return [f];
    if (placed.has(key)) return [];
    placed.add(key);
    return groups.get(key)!.sort((a, b) => partOf(a, key) - partOf(b, key));
  });
}
