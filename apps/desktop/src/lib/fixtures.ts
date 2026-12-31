// Invented fics for the logic tests. Nothing here is from a real fic.
import type { FicSummary } from '../api/types';

export const makeFic = (over: Partial<FicSummary> & Pick<FicSummary, 'id' | 'title'>): FicSummary => ({
  author: 'fernlark',
  fandoms: [],
  pairing: null,
  words: 10_000,
  chapters: 1,
  reading_status: 'to_read',
  fic_status: 'finished',
  new_chapters: 0,
  gone: false,
  site: 'ao3',
  review_count: 0,
  typos_unsure: 0,
  typos_new: 0,
  shelves: [],
  series: [],
  added_at: '2026-10-01T00:00:00.000Z',
  cover: '',
  removed: false,
  progress: null,
  last_read_at: null,
  ...over,
});

export const FIXTURE_FICS: FicSummary[] = [
  makeFic({ id: 1, title: 'The Ledger Under the Stairs', author: 'oldchalk', fandoms: [{ id: 1, name: 'Tidewatch', colour: '#2f5468' }], pairing: 'Ines / Marlow', words: 187_000, reading_status: 'reading' }),
  makeFic({ id: 2, title: 'A Quiet Lantern', author: 'Zoë Harbour', fandoms: [{ id: 2, name: 'Nine Lanterns', colour: '#6b3a52' }], pairing: null, words: 9_500, fic_status: 'ongoing' }),
  makeFic({ id: 3, title: 'Borrowed Weather', author: 'ninth_lantern', fandoms: [{ id: 3, name: 'Hollow Keep', colour: '#2f5a3a' }], pairing: 'Wren / Ines', words: 129_000, reading_status: 'read' }),
  makeFic({ id: 4, title: 'An Orchard in Autumn', author: 'brackenfold', fandoms: [{ id: 3, name: 'Hollow Keep', colour: '#2f5a3a' }, { id: 4, name: 'Saltroad', colour: '#4b4a7a' }], pairing: 'Wren / Marlow', words: 54_000, fic_status: 'abandoned', site: 'ffnet' }),
  makeFic({ id: 5, title: 'Zero Hour at the Quay', author: 'marrowgate', pairing: 'Sol / Tobias', words: 250_000, reading_status: 'reading', fic_status: 'unknown', site: 'other' }),
  makeFic({ id: 6, title: 'The Understudy', author: 'quillfeather', fandoms: [{ id: 2, name: 'Nine Lanterns', colour: '#6b3a52' }], pairing: 'Sol / Tobias', words: 61_000 }),
  makeFic({ id: 7, title: 'Glasshouse Rules', author: 'inkandtide', fandoms: [{ id: 5, name: 'Glasshouse', colour: '#5d5a2e' }], words: 39_000, reading_status: 'read', review_count: 2 }),
  makeFic({ id: 8, title: 'A Draft Nobody Asked For', author: 'quillfeather', removed: true, words: 4_300 }),
  makeFic({ id: 9, title: 'Ångström and Other Tides', author: 'saltmarsh_owl', words: 99_999, reading_status: 'read' }),
];
