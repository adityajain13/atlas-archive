import { splitPairings } from './pairings';
import type { FicSummary, ReadingStatus, Site } from '../api/types';
import { fold } from './fold';
import { sortFics, type SortDir, type SortKey } from './sortFics';

export type LengthBucket = 'under10' | '10to50' | '50to100' | '100to200' | 'over200';
export const LENGTHS: { value: LengthBucket; label: string }[] = [
  { value: 'under10', label: 'Under 10k' },
  { value: '10to50', label: '10k to 50k' },
  { value: '50to100', label: '50k to 100k' },
  { value: '100to200', label: '100k to 200k' },
  { value: 'over200', label: 'Over 200k' },
];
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
export const SORT_KEYS: SortKey[] = ['title', 'author', 'fandom', 'pairing', 'words', 'reading'];

// Every filter lives in the URL. An empty value means "any".
export type StoryFilter = 'ongoing' | 'finished' | 'abandoned';

export interface Filters {
  q: string;
  fandom: string; // a fandom id, as text
  pairing: string; // a pairing as written, or "none" for fics with no pairing
  reading: '' | ReadingStatus;
  length: '' | LengthBucket;
  story: '' | StoryFilter;
  news: boolean; // only fics with chapters that arrived by themselves and are not opened yet
  site: '' | Site;
  removed: boolean;
  sort: SortKey;
  dir: SortDir;
}

export const DEFAULT_SORT: SortKey = 'title';

export function parseFilters(params: URLSearchParams): Filters {
  const sort = params.get('sort');
  const dir = params.get('dir');
  const reading = params.get('reading');
  const length = params.get('length');
  const story = params.get('story');
  const site = params.get('site');
  return {
    q: params.get('q') ?? '',
    fandom: params.get('fandom') ?? '',
    pairing: params.get('pairing') ?? '',
    reading: READING.some((r) => r.value === reading) ? (reading as ReadingStatus) : '',
    length: LENGTHS.some((l) => l.value === length) ? (length as LengthBucket) : '',
    story: STORY.some((s) => s.value === story) ? (story as StoryFilter) : '',
    news: params.get('new') === '1',
    site: SITES.some((s) => s.value === site) ? (site as Site) : '',
    removed: params.get('removed') === '1',
    sort: SORT_KEYS.includes(sort as SortKey) ? (sort as SortKey) : DEFAULT_SORT,
    dir: dir === 'asc' || dir === 'desc' ? dir : 'asc',
  };
}

// Writes only what differs from the defaults, so a plain list has a plain address.
export function serializeFilters(f: Filters): URLSearchParams {
  const p = new URLSearchParams();
  if (f.q) p.set('q', f.q);
  if (f.fandom) p.set('fandom', f.fandom);
  if (f.pairing) p.set('pairing', f.pairing);
  if (f.reading) p.set('reading', f.reading);
  if (f.length) p.set('length', f.length);
  if (f.story) p.set('story', f.story);
  if (f.news) p.set('new', '1');
  if (f.site) p.set('site', f.site);
  if (f.removed) p.set('removed', '1');
  if (f.sort !== DEFAULT_SORT) p.set('sort', f.sort);
  if (f.sort !== DEFAULT_SORT || f.dir !== 'asc') p.set('dir', f.dir);
  return p;
}

export function lengthBucket(words: number): LengthBucket {
  if (words < 10_000) return 'under10';
  if (words < 50_000) return '10to50';
  if (words < 100_000) return '50to100';
  if (words < 200_000) return '100to200';
  return 'over200';
}

export function hasActiveFilter(f: Filters): boolean {
  return Boolean(f.q || f.fandom || f.pairing || f.reading || f.length || f.story || f.news || f.site || f.removed);
}

// Every word typed must be found in one of the searched fields, in any order.
export function matchesSearch(fic: FicSummary, q: string): boolean {
  const words = fold(q).split(/\s+/).filter(Boolean);
  if (words.length === 0) return true;
  const fields = [fic.title, fic.author, fic.pairing ?? '', ...fic.fandoms.map((x) => x.name)].map(fold);
  return words.every((word) => fields.some((field) => field.includes(word)));
}

export function applyFilters(list: FicSummary[], f: Filters): FicSummary[] {
  const kept = list.filter((fic) => {
    if (fic.removed !== f.removed) return false;
    if (!matchesSearch(fic, f.q)) return false;
    if (f.fandom && !fic.fandoms.some((x) => String(x.id) === f.fandom)) return false;
    if (f.pairing) {
      if (f.pairing === 'none' ? fic.pairing !== null : !splitPairings(fic.pairing).includes(f.pairing)) return false;
    }
    if (f.reading && fic.reading_status !== f.reading) return false;
    if (f.length && lengthBucket(fic.words) !== f.length) return false;
    if (f.story && fic.fic_status !== f.story) return false;
    if (f.news && fic.new_chapters <= 0) return false;
    if (f.site && fic.site !== f.site) return false;
    return true;
  });
  return sortFics(kept, f.sort, f.dir);
}

// The pairings to choose from: those of the chosen fandom, or all of them.
export function pairingsIn(list: FicSummary[], fandom: string): string[] {
  const inFandom = fandom ? list.filter((f) => f.fandoms.some((x) => String(x.id) === fandom)) : list;
  return [...new Set(inFandom.flatMap((f) => splitPairings(f.pairing)))].sort((a, b) => a.localeCompare(b, 'en', { sensitivity: 'base' }));
}
