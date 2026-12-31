import { splitPairings } from './pairings';
import type { FicSummary, ReadingStatus, Site } from '../api/types';
import { fold } from './fold';
import { membersOf, seriesKey } from './series';
import { sortFics, type SortDir, type SortKey } from './sortFics';

export type LengthBucket = 'under1' | '1to5' | '5to10' | '10to25' | '25to50' | '50to100' | '100to200' | 'over200';
export const LENGTHS: { value: LengthBucket; label: string }[] = [
  { value: 'under1', label: 'Under 1k' },
  { value: '1to5', label: '1k to 5k' },
  { value: '5to10', label: '5k to 10k' },
  { value: '10to25', label: '10k to 25k' },
  { value: '25to50', label: '25k to 50k' },
  { value: '50to100', label: '50k to 100k' },
  { value: '100to200', label: '100k to 200k' },
  { value: 'over200', label: 'Over 200k' },
];
// The site of a story's link; null for anything else.
export function siteOfLink(link: string): 'ao3' | 'ffnet' | null {
  const m = /^(?:https?:\/\/)?(?:www\.|m\.)?(archiveofourown\.org\/(?:collections\/[^/]+\/)?works|fanfiction\.net\/s)\/\d+/i.exec(link.trim());
  return m ? (m[1].toLowerCase().startsWith('archive') ? 'ao3' : 'ffnet') : null;
}
export const SITES: { value: Site; label: string }[] = [
  { value: 'ao3', label: 'AO3' },
  { value: 'ffnet', label: 'FF.net' },
  { value: 'other', label: 'Other' },
];
export const READING: { value: ReadingStatus; label: string }[] = [
  { value: 'to_read', label: 'To read' },
  { value: 'reading', label: 'Reading' },
  { value: 'read', label: 'Read' },
];
// The story's own state, from the story page. Finished and Unknown are not separate choices in the filter.
export const STORY: { value: StoryFilter; label: string }[] = [
  { value: 'ongoing', label: 'Ongoing' },
  { value: 'finished', label: 'Finished' },
  { value: 'abandoned', label: 'Abandoned' },
];
const SORT_KEYS: SortKey[] = ['title', 'author', 'fandom', 'pairing', 'words', 'reading'];

// Every filter lives in the URL. A list with nothing in it means "any"; with several, a fic needs only one of them.
export type StoryFilter = 'ongoing' | 'finished' | 'abandoned';

export interface Filters {
  q: string;
  fandom: string[]; // fandom ids, as text
  pairing: string[]; // pairings as written, or "none" for fics with no pairing
  reading: ReadingStatus[];
  length: LengthBucket[];
  story: StoryFilter[];
  news: boolean; // only fics with chapters that arrived by themselves and are not opened yet
  site: Site[];
  shelf: string[]; // the person's own, or NO_SHELF
  series: string | null; // a series key, see lib/series.ts
  removed: boolean;
  sort: SortKey;
  dir: SortDir;
}

const DEFAULT_SORT: SortKey = 'title';

// The values of one filter that the app knows, each once and in the app's own order.
function known<T extends string>(params: URLSearchParams, name: string, choices: { value: T }[]): T[] {
  const all = params.getAll(name);
  return choices.map((c) => c.value).filter((v) => all.includes(v));
}
const some = (params: URLSearchParams, name: string) => [...new Set(params.getAll(name).filter(Boolean))];

export function parseFilters(params: URLSearchParams): Filters {
  const sort = params.get('sort');
  const dir = params.get('dir');
  return {
    q: params.get('q') ?? '',
    fandom: some(params, 'fandom'),
    pairing: some(params, 'pairing'),
    reading: known(params, 'reading', READING),
    length: known(params, 'length', LENGTHS),
    story: known(params, 'story', STORY),
    news: params.get('new') === '1',
    site: known(params, 'site', SITES),
    shelf: some(params, 'shelf'),
    series: params.get('series'),
    removed: params.get('removed') === '1',
    sort: SORT_KEYS.includes(sort as SortKey) ? (sort as SortKey) : DEFAULT_SORT,
    dir: dir === 'asc' || dir === 'desc' ? dir : 'asc',
  };
}

// Writes only what differs from the defaults, so a plain list has a plain address.
export function serializeFilters(f: Filters): URLSearchParams {
  const p = new URLSearchParams();
  if (f.q) p.set('q', f.q);
  for (const name of ['fandom', 'pairing', 'reading', 'length', 'story'] as const) for (const v of f[name]) p.append(name, v);
  if (f.news) p.set('new', '1');
  for (const v of f.site) p.append('site', v);
  for (const v of f.shelf) p.append('shelf', v);
  if (f.series) p.set('series', f.series);
  if (f.removed) p.set('removed', '1');
  if (f.sort !== DEFAULT_SORT) p.set('sort', f.sort);
  if (f.sort !== DEFAULT_SORT || f.dir !== 'asc') p.set('dir', f.dir);
  return p;
}

export function lengthBucket(words: number): LengthBucket {
  if (words < 1_000) return 'under1';
  if (words < 5_000) return '1to5';
  if (words < 10_000) return '5to10';
  if (words < 25_000) return '10to25';
  if (words < 50_000) return '25to50';
  if (words < 100_000) return '50to100';
  if (words < 200_000) return '100to200';
  return 'over200';
}

export function hasActiveFilter(f: Filters): boolean {
  return Boolean(f.q || f.news || f.removed || f.series || [f.fandom, f.pairing, f.reading, f.length, f.story, f.site, f.shelf].some((x) => x.length > 0));
}

// Every word typed must be found in one of the searched fields, in any order.
export function matchesSearch(fic: FicSummary, q: string): boolean {
  const words = fold(q).split(/\s+/).filter(Boolean);
  if (words.length === 0) return true;
  const fields = [fic.title, fic.author, fic.pairing ?? '', ...fic.fandoms.map((x) => x.name), ...fic.series.map((x) => x.name)].map(fold);
  return words.every((word) => fields.some((field) => field.includes(word)));
}

const fits = <T>(chosen: T[], value: T) => chosen.length === 0 || chosen.includes(value);

export function applyFilters(list: FicSummary[], f: Filters): FicSummary[] {
  const kept = list.filter((fic) => {
    if (fic.removed !== f.removed) return false;
    if (!matchesSearch(fic, f.q)) return false;
    if (f.fandom.length > 0 && !fic.fandoms.some((x) => f.fandom.includes(String(x.id)))) return false;
    if (f.pairing.length > 0) {
      const has = fic.pairing === null ? ['none'] : splitPairings(fic.pairing);
      if (!has.some((x) => f.pairing.includes(x))) return false;
    }
    if (!fits(f.reading, fic.reading_status) || !fits(f.length, lengthBucket(fic.words)) || !fits(f.site, fic.site)) return false;
    if (!fits(f.story as string[], fic.fic_status)) return false;
    if (f.news && fic.new_chapters <= 0) return false;
    if (f.shelf.length > 0 && !(fic.shelves.length === 0 ? ['none'] : fic.shelves).some((x) => f.shelf.includes(x))) return false;
    if (f.series && !fic.series.some((x) => seriesKey(x) === f.series)) return false;
    return true;
  });
  // One series alone is shown in its order.
  if (f.series && !f.removed && f.sort === DEFAULT_SORT) {
    const parts = membersOf(kept, f.series);
    return f.dir === 'asc' ? parts : parts.reverse();
  }
  return sortFics(kept, f.sort, f.dir);
}

// The pairings to choose from: those of the chosen fandoms, or all of them.
export function pairingsIn(list: FicSummary[], fandoms: string[]): string[] {
  const inFandoms = fandoms.length > 0 ? list.filter((f) => f.fandoms.some((x) => fandoms.includes(String(x.id)))) : list;
  return [...new Set(inFandoms.flatMap((f) => splitPairings(f.pairing)))].sort((a, b) => a.localeCompare(b, 'en', { sensitivity: 'base' }));
}
