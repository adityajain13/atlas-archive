import type { FicSummary } from '../api/types';
import { splitPairings } from './pairings';

// Not the name of one person.
const NOBODY = ['', 'Unknown author', 'Anonymous', 'orphan_account'];

export interface Count {
  name: string;
  fics: number;
  words: number;
}
export interface Lifetime {
  fics: number;
  words: number;
  chapters: number;
  fandoms: Count[];
  pairings: Count[];
  authors: Count[];
  longest: FicSummary[];
}

function count(list: FicSummary[], names: (f: FicSummary) => string[]): Count[] {
  const found = new Map<string, Count>();
  for (const f of list) {
    for (const name of new Set(names(f))) {
      const c = found.get(name) ?? { name, fics: 0, words: 0 };
      c.fics += 1;
      c.words += f.words;
      found.set(name, c);
    }
  }
  return [...found.values()].sort((a, b) => b.fics - a.fics || b.words - a.words || a.name.localeCompare(b.name));
}

// Everything marked Read, each fic once, whenever it was read.
export function lifetime(fics: FicSummary[]): Lifetime {
  const read = fics.filter((f) => !f.removed && f.reading_status === 'read');
  return {
    fics: read.length,
    words: read.reduce((n, f) => n + f.words, 0),
    chapters: read.reduce((n, f) => n + f.chapters, 0),
    fandoms: count(read, (f) => f.fandoms.map((x) => x.name)),
    pairings: count(read, (f) => splitPairings(f.pairing)),
    authors: count(read, (f) => (NOBODY.includes(f.author) ? [] : [f.author])),
    longest: [...read].sort((a, b) => b.words - a.words || a.id - b.id).slice(0, 5),
  };
}

// A novel is about 90,000 words, which makes a large number easy to picture.
export const novels = (words: number) => Math.round(words / 90_000);
