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

// How the shelves themselves stand under each other, for the fandoms and the person's own.
export type ShelfOrder = 'most' | 'fewest' | 'name' | 'read' | 'unread' | 'recent';
export const SHELF_ORDERS: { value: ShelfOrder; label: string }[] = [
  { value: 'most', label: 'Most fics' },
  { value: 'fewest', label: 'Fewest fics' },
  { value: 'name', label: 'Name' },
  { value: 'read', label: 'Most read' },
  { value: 'unread', label: 'Least read' },
  { value: 'recent', label: 'Last read' },
];
export function shelfOrder(by: Grouping, chosen: Record<string, string>): ShelfOrder {
  return SHELF_ORDERS.find((o) => o.value === chosen[by])?.value ?? (by === 'mine' ? 'name' : 'most');
}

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

// Read means the fics marked Read. Shelves that come out even go by the number of fics, and then by name.
function sortShelves(shelves: ShelfOf[], order: ShelfOrder): ShelfOf[] {
  const read = (s: ShelfOf) => s.list.filter((f) => f.reading_status === 'read').length;
  const last = (s: ShelfOf) => s.list.reduce((t, f) => (f.last_read_at && f.last_read_at > t ? f.last_read_at : t), '');
  const name = (a: ShelfOf, b: ShelfOf) => a.title.localeCompare(b.title, 'en', { sensitivity: 'base', numeric: true });
  const first: Record<ShelfOrder, (a: ShelfOf, b: ShelfOf) => number> = {
    most: () => 0,
    fewest: (a, b) => a.list.length - b.list.length,
    name,
    read: (a, b) => read(b) - read(a),
    unread: (a, b) => read(a) - read(b),
    recent: (a, b) => last(b).localeCompare(last(a)),
  };
  return [...shelves].sort((a, b) => first[order](a, b) || b.list.length - a.list.length || name(a, b));
}

// The shelves of the Library, each sorted as the person last chose for it. Only shelves with a fic are here.
export function shelvesOf(fics: FicSummary[], by: Grouping, sorts: Record<string, string>, order: ShelfOrder = shelfOrder(by, {})): ShelfOf[] {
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
    shelves = sortShelves([...found.values()], order);
    shelves.push({ key: 'fandom-none', title: 'No fandom', sort: 'title', list: live.filter((f) => f.fandoms.length === 0), all: null });
  } else {
    const own = shelfNames(live).map((name): ShelfOf => ({ key: `mine-${name}`, title: name, sort: 'title', list: live.filter((f) => f.shelves.includes(name)), all: `/all?${new URLSearchParams({ shelf: name })}`, own: name }));
    shelves = sortShelves(own, order);
    shelves.push({ key: 'mine-none', title: 'Not on a shelf of yours', sort: 'title', list: live.filter((f) => f.shelves.length === 0), all: `/all?shelf=${NO_SHELF}` });
  }
  return shelves
    .filter((s) => s.list.length > 0)
    .map((s) => {
      const sort = SHELF_SORTS.find((x) => x.value === sorts[s.key])?.value ?? s.sort;
      return { ...s, sort, list: sortShelf(s.list, sort) };
    });
}
