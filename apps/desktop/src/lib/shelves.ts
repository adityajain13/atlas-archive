import type { FicSummary, ReadingStatus } from '../api/types';
import { keepSeries } from './series';
import { sortFics } from './sortFics';

// How the Library is put on shelves.
export type Grouping = 'status' | 'fandoms' | 'mine';
export const GROUPINGS: { value: Grouping; label: string }[] = [
  { value: 'status', label: 'Reading status' },
  { value: 'fandoms', label: 'Fandoms' },
  { value: 'mine', label: 'Mine' },
];
export const isGrouping = (v: unknown): v is Grouping => GROUPINGS.some((g) => g.value === v);

export type ShelfSort = 'read' | 'title' | 'author' | 'short' | 'long' | 'new';
export const SHELF_SORTS: { value: ShelfSort; label: string }[] = [
  { value: 'title', label: 'Title' },
  { value: 'author', label: 'Author' },
  { value: 'read', label: 'Last read' },
  { value: 'new', label: 'Newest here' },
  { value: 'long', label: 'Longest first' },
  { value: 'short', label: 'Shortest first' },
];

export interface ShelfOf {
  // Names the shelf in what is remembered about it.
  key: string;
  title: string;
  list: FicSummary[];
  sort: ShelfSort;
  // All fics, with only the ones on this shelf. Null where All fics has no such filter.
  all: string | null;
  // One of the person's own, which they can rename.
  own?: string;
}

const STATUS: { status: ReadingStatus; title: string; sort: ShelfSort }[] = [
  { status: 'reading', title: 'Reading', sort: 'read' },
  { status: 'to_read', title: 'To read', sort: 'title' },
  { status: 'read', title: 'Read', sort: 'title' },
];
export const NO_SHELF = 'none';

// A fic that was never opened goes last.
function byLastRead(a: FicSummary, b: FicSummary): number {
  if (a.last_read_at === b.last_read_at) return a.id - b.id;
  if (a.last_read_at === null) return 1;
  if (b.last_read_at === null) return -1;
  return a.last_read_at < b.last_read_at ? 1 : -1;
}

// By name, the parts of a series stand together, in order.
export function sortShelf(list: FicSummary[], sort: ShelfSort): FicSummary[] {
  switch (sort) {
    case 'read':
      return [...list].sort(byLastRead);
    case 'new':
      return [...list].sort((a, b) => b.added_at.localeCompare(a.added_at) || b.id - a.id);
    case 'long':
      return sortFics(list, 'words', 'desc');
    case 'short':
      return sortFics(list, 'words', 'asc');
    default:
      return keepSeries(sortFics(list, sort, 'asc'));
  }
}

// The person's own shelves, by name.
export function shelfNames(fics: FicSummary[]): string[] {
  return [...new Set(fics.filter((f) => !f.removed).flatMap((f) => f.shelves))].sort((a, b) => a.localeCompare(b, 'en', { sensitivity: 'base', numeric: true }));
}

// The shelves of the Library, each sorted as the person last chose for it. Only shelves with a fic are here.
export function shelvesOf(fics: FicSummary[], by: Grouping, sorts: Record<string, string>): ShelfOf[] {
  const live = fics.filter((f) => !f.removed);
  let shelves: ShelfOf[];
  if (by === 'status') {
    shelves = STATUS.map((s) => ({ key: s.status, title: s.title, sort: s.sort, list: live.filter((f) => f.reading_status === s.status), all: `/all?reading=${s.status}` }));
  } else if (by === 'fandoms') {
    const found = new Map<number, ShelfOf>();
    for (const f of live) {
      for (const x of f.fandoms) {
        const shelf = found.get(x.id) ?? { key: `fandom-${x.id}`, title: x.name, sort: 'title', list: [], all: `/all?fandom=${x.id}` };
        shelf.list.push(f);
        found.set(x.id, shelf);
      }
    }
    // The fandoms with the most to read come first.
    shelves = [...found.values()].sort((a, b) => b.list.length - a.list.length || a.title.localeCompare(b.title));
    shelves.push({ key: 'fandom-none', title: 'No fandom', sort: 'title', list: live.filter((f) => f.fandoms.length === 0), all: null });
  } else {
    shelves = shelfNames(live).map((name) => ({ key: `mine-${name}`, title: name, sort: 'title', list: live.filter((f) => f.shelves.includes(name)), all: `/all?${new URLSearchParams({ shelf: name })}`, own: name }));
    shelves.push({ key: 'mine-none', title: 'Not on a shelf of yours', sort: 'title', list: live.filter((f) => f.shelves.length === 0), all: `/all?shelf=${NO_SHELF}` });
  }
  return shelves
    .filter((s) => s.list.length > 0)
    .map((s) => {
      const sort = SHELF_SORTS.find((x) => x.value === sorts[s.key])?.value ?? s.sort;
      return { ...s, sort, list: sortShelf(s.list, sort) };
    });
}
