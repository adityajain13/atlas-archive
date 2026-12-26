import type { FicSummary, ReadingStatus, FicStatus } from '../api/types';

export type SortKey = 'title' | 'author' | 'fandom' | 'pairing' | 'words' | 'status' | 'reading';
export type SortDir = 'asc' | 'desc';

const STATUS_RANK: Record<FicStatus, number> = { finished: 0, ongoing: 1, abandoned: 2, unknown: 3 };
const READING_RANK: Record<ReadingStatus, number> = { to_read: 0, reading: 1, read: 2 };

// Titles ignore a leading The, A or An, so "The Ledger" sorts under L.
export function sortTitle(title: string): string {
  return title.replace(/^(the|a|an)\s+/i, '');
}

const collator = new Intl.Collator('en', { sensitivity: 'base', numeric: true });

// The first direction a column takes when its header is pressed: text A to Z, numbers largest first.
export function firstDirection(key: SortKey): SortDir {
  return key === 'words' ? 'desc' : 'asc';
}

function valueOf(fic: FicSummary, key: SortKey): string | number | null {
  switch (key) {
    case 'title':
      return sortTitle(fic.title);
    case 'author':
      return fic.author;
    case 'fandom':
      return fic.fandoms[0]?.name ?? null;
    case 'pairing':
      return fic.pairing;
    case 'words':
      return fic.words;
    case 'status':
      return STATUS_RANK[fic.fic_status];
    case 'reading':
      return READING_RANK[fic.reading_status];
  }
}

// Empty values sort last in either direction, so a column of blanks never tops the list.
export function sortFics(list: FicSummary[], key: SortKey, dir: SortDir): FicSummary[] {
  const sign = dir === 'asc' ? 1 : -1;
  return [...list].sort((a, b) => {
    const va = valueOf(a, key);
    const vb = valueOf(b, key);
    if (va === null && vb === null) return a.id - b.id;
    if (va === null) return 1;
    if (vb === null) return -1;
    let cmp: number;
    if (typeof va === 'number' && typeof vb === 'number') cmp = va - vb;
    else cmp = collator.compare(String(va), String(vb));
    if (cmp === 0) return a.id - b.id;
    return cmp * sign;
  });
}
