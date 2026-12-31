// In-memory library for the browser and tests. Every title, name, author and passage here is invented.
import { siteOfLink } from '../lib/filters';
import type { Backend, SiteWindow } from './backend';
import { findLinks } from '../lib/links';
import { createMockSync } from './mockSync';
import { createMockReader } from './mockReader';
import { createMockListen } from './mockListen';
import { createMockCurrent } from './mockCurrent';
import type {
  Decision,
  EditOffer,
  FandomRef,
  FetchStep,
  SiteRead,
  LinkView,
  ListedFic,
  SearchFound,
  SeriesPart,
  OwnListRead,
  FandomRow,
  FicDetail,
  FicPatch,
  FicStatus,
  FicSummary,
  EditSaved,
  FixItem,
  FixKind,
  FixRef,
  FixState,
  ImportOutcome,
  ImportProgress,
  ItemRef,
  PassageItem,
  ReadingStatus,
  SentenceAt,
  Site,
  SpotPlace,
} from './types';

interface Fandom extends FandomRef {}

// One of the person's edits in the reader. everywhere: the word or words are changed in the whole book.
interface MockEdit extends FixItem {
  everywhere: boolean;
}

const FANDOMS: Fandom[] = [
  { id: 1, name: 'Tidewatch', colour: '#1d2f4a' },
  { id: 2, name: 'Nine Lanterns', colour: '#4d2a45' },
  { id: 3, name: 'Hollow Keep', colour: '#1c4a36' },
  { id: 4, name: 'Saltroad', colour: '#3b2a57' },
  { id: 5, name: 'Glasshouse', colour: '#215a5e' },
  { id: 6, name: 'Orrery Lane', colour: '#1e5558' },
  { id: 7, name: 'Kestrel Bay', colour: '#46305f' },
];

const AUTHORS = ['fernlark', 'marrowgate', 'oldchalk', 'quillfeather', 'brackenfold', 'inkandtide', 'saltmarsh_owl', 'ninth_lantern'];

// Hand-written fixtures first, so the edge cases are always present: long titles, a crossover, no fandom, no pairing,
// a removed fic, an abandoned fic, a site other than AO3 or FF.net.
interface Seed {
  title: string;
  author: string;
  fandoms: number[];
  pairing: string | null;
  words: number;
  chapters: number;
  reading: ReadingStatus;
  status: FicStatus;
  site: Site;
  removed?: boolean;
}

const SEEDS: Seed[] = [
  { title: 'The Salt Ledger Between Two Tides', author: 'saltmarsh_owl', fandoms: [1], pairing: 'Ines / Marlow', words: 187000, chapters: 32, reading: 'reading', status: 'finished', site: 'ao3' },
  { title: 'A Reasonable Amount of Lanterns, Counted Twice Over, Under Protest', author: 'quillfeather', fandoms: [2], pairing: 'Petra / Sol', words: 54000, chapters: 9, reading: 'reading', status: 'ongoing', site: 'ffnet' },
  { title: 'Borrowed Weather', author: 'ninth_lantern', fandoms: [3], pairing: 'Wren / Ines', words: 129000, chapters: 21, reading: 'reading', status: 'finished', site: 'ao3' },
  { title: 'Tin Crown', author: 'marrowgate', fandoms: [4], pairing: null, words: 298000, chapters: 41, reading: 'reading', status: 'finished', site: 'ffnet' },
  { title: 'Low Tide Letters', author: 'saltmarsh_owl', fandoms: [1], pairing: 'Petra / Sol', words: 46000, chapters: 12, reading: 'reading', status: 'finished', site: 'ao3' },
  { title: 'Paper Harbour', author: 'inkandtide', fandoms: [2], pairing: null, words: 112000, chapters: 18, reading: 'reading', status: 'ongoing', site: 'ao3' },
  { title: 'Seven Winters at Hollow Keep', author: 'brackenfold', fandoms: [3], pairing: 'Wren / Tobias', words: 212000, chapters: 27, reading: 'to_read', status: 'finished', site: 'ao3' },
  { title: 'What the Cartographer Left Out', author: 'inkandtide', fandoms: [4], pairing: 'Ines / Marlow', words: 88000, chapters: 14, reading: 'to_read', status: 'finished', site: 'ffnet' },
  { title: 'Second Bell, Third Year', author: 'oldchalk', fandoms: [2], pairing: null, words: 341000, chapters: 52, reading: 'to_read', status: 'abandoned', site: 'ffnet' },
  { title: 'The Understudy', author: 'quillfeather', fandoms: [2], pairing: 'Sol / Tobias', words: 61000, chapters: 11, reading: 'to_read', status: 'finished', site: 'ao3' },
  { title: 'Salt and Iron', author: 'brackenfold', fandoms: [3, 4], pairing: 'Wren / Marlow', words: 154000, chapters: 24, reading: 'to_read', status: 'finished', site: 'ao3' },
  { title: 'Glasshouse Rules', author: 'inkandtide', fandoms: [5], pairing: 'Sol / Marlow', words: 39000, chapters: 8, reading: 'read', status: 'finished', site: 'ao3' },
  { title: 'Every Door But One', author: 'oldchalk', fandoms: [4], pairing: null, words: 73000, chapters: 15, reading: 'read', status: 'abandoned', site: 'other' },
  { title: 'Notes From a Kitchen That Never Closed Once in Forty Years, Mostly About Bread', author: 'fernlark', fandoms: [], pairing: null, words: 8200, chapters: 1, reading: 'to_read', status: 'finished', site: 'ao3' },
  { title: 'An Orrery Shorter Than It Looks', author: 'fernlark', fandoms: [6], pairing: null, words: 9100, chapters: 1, reading: 'read', status: 'finished', site: 'ao3' },
  { title: 'The Dinner Party Nobody Booked', author: 'marrowgate', fandoms: [], pairing: 'Wren / Petra', words: 15400, chapters: 3, reading: 'to_read', status: 'ongoing', site: 'ffnet' },
  { title: 'Kestrel Bay, Off Season', author: 'brackenfold', fandoms: [7, 6], pairing: 'Tobias / Sol', words: 64000, chapters: 10, reading: 'to_read', status: 'ongoing', site: 'ao3' },
  { title: 'A Draft Nobody Asked For', author: 'quillfeather', fandoms: [1], pairing: null, words: 4300, chapters: 2, reading: 'read', status: 'unknown', site: 'other', removed: true },
];

// A seeded generator so the rest of the library is the same on every load.
function rng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const TITLE_WORDS = ['Lantern', 'Harbour', 'Winter', 'Ledger', 'Tide', 'Orchard', 'Kettle', 'Garden', 'Rope', 'Glass', 'Bell', 'Map', 'Harvest', 'Stair', 'Door', 'Quarry', 'Signal', 'Moth', 'Clock', 'Ferry'];
const TITLE_FRAMES = ['The {a} Years', 'Under the {a}', 'A {a} for {b}', 'Where the {a} Stops', '{a} and {b}', 'Notes on a {a}'];
const PAIRINGS = ['Ines / Marlow', 'Petra / Sol', 'Wren / Ines', 'Sol / Tobias', 'Wren / Tobias', null, null];

function generated(count: number): Seed[] {
  const r = rng(20261225);
  const pick = <T,>(list: T[]): T => list[Math.floor(r() * list.length)];
  const out: Seed[] = [];
  for (let i = 0; i < count; i++) {
    const frame = pick(TITLE_FRAMES);
    const title = frame.replace('{a}', pick(TITLE_WORDS)).replace('{b}', pick(TITLE_WORDS));
    const fandomCount = r() < 0.12 ? 0 : r() < 0.2 ? 2 : 1;
    const fandoms = Array.from({ length: fandomCount }, () => 1 + Math.floor(r() * FANDOMS.length)).filter(
      (v, idx, arr) => arr.indexOf(v) === idx,
    );
    const statusRoll = r();
    const status: FicStatus = statusRoll < 0.6 ? 'finished' : statusRoll < 0.8 ? 'ongoing' : statusRoll < 0.92 ? 'abandoned' : 'unknown';
    const chapters = 1 + Math.floor(r() * 40);
    out.push({
      title,
      author: pick(AUTHORS),
      fandoms,
      pairing: pick(PAIRINGS),
      words: 3000 + Math.floor(r() * 300000),
      chapters,
      reading: pick<ReadingStatus>(['to_read', 'reading', 'read']),
      status,
      site: pick<Site>(['ao3', 'ao3', 'ffnet', 'other']),
      removed: r() < 0.03,
    });
  }
  return out;
}

const WHY_BY_KIND: Record<string, string[][]> = {
  "Author's note": [['Starts with "I"', 'Talks to readers, not to a character'], ['Says sorry for the delay']],
  Disclaimer: [['Says who owns the characters'], ['Standard disclaimer wording']],
  'Repeated chapter title': [['Same words as the chapter heading']],
  'Thanks to a beta reader': [['Names a helper', 'Sits at the end of the chapter']],
  'Reply to reviews': [['Answers named readers', 'Second person to the reviewer']],
  Recap: [['Looks like a recap, but could be how the chapter opens']],
  Translation: [['Looks like a translation, so it would normally stay']],
};

const CUT_TEXTS: [string, string][] = [
  ["Author's note", 'Sorry this one took so long. School has been a lot, and I wanted to get the ferry scene right.'],
  ['Disclaimer', 'I do not own these characters. No money is being made from this story.'],
  ['Repeated chapter title', 'Chapter Seven: The Quiet Room'],
  ['Thanks to a beta reader', 'Huge thanks to my beta for catching every comma I missed.'],
  ['Reply to reviews', 'To the reader who asked about the bridge: yes, you were right about the bridge.'],
];

const KEEP_TEXTS: string[] = [
  'The letter read: "Keep the lamp lit until the boats come in."',
  'Hallo, fremder. The bells ring at nine.',
];

const CHAPTER_WORDS = ['The Ledger', 'Salt on the Stairs', 'A Door in the Lamp Room', 'Low Water', 'The Long Table', 'Rain on the Slates', 'Ferry Bell', 'The Map Room'];

// The fic list, built once. ids start at 1.
// How many fics the mock library holds. The default is the fixture set; the perf builds set VITE_MOCK_FICS, and
// VITE_MOCK_EMPTY=1 gives an empty library. Both are read when the library is made, never in the shipped Tauri path.
function fixtureSeeds(): Seed[] {
  const env = import.meta.env;
  const total = Number(env.VITE_MOCK_FICS ?? 45);
  const extra = Math.max(0, (Number.isFinite(total) ? total : 45) - SEEDS.length);
  return [...SEEDS, ...generated(extra)].slice(0, Math.max(0, Number.isFinite(total) ? total : 45));
}
const emptyLibrary = () => import.meta.env.VITE_MOCK_EMPTY === '1';

interface Stored {
  summary: FicSummary;
  detail: FicDetail;
  passages: PassageItem[];
}

// Five drawings for the lower half of a cover. Each fic gets one, by its id, so neighbours differ.
function patternSvg(seed: number): string {
  const stroke = 'stroke="#cfd8e0" stroke-opacity="0.35" fill="none" stroke-width="1.5"';
  switch (seed % 5) {
    case 0:
      return `<path d="M0 190 Q 25 176 50 190 T 100 190 T 150 190 T 200 190 M0 210 Q 25 196 50 210 T 100 210 T 150 210 T 200 210" ${stroke}/>`;
    case 1:
      return [0, 1, 2, 3].map((i) => `<circle cx="150" cy="205" r="${14 + i * 13}" ${stroke}/>`).join('');
    case 2:
      return Array.from({ length: 9 }, (_, i) => `<line x1="${i * 28 - 40}" y1="300" x2="${i * 28 + 50}" y2="150" ${stroke}/>`).join('');
    case 3:
      return Array.from({ length: 14 }, (_, i) => `<line x1="${12 + i * 14}" y1="${262 - ((i * 37) % 80)}" x2="${12 + i * 14}" y2="262" ${stroke}/>`).join('');
    default:
      return Array.from({ length: 9 }, (_, i) => `<line x1="100" y1="300" x2="${i * 25}" y2="170" ${stroke}/>`).join('');
  }
}

function coverFor(title: string, author: string, fandom: Fandom | undefined, words: number, seed: number): string {
  const bg = fandom?.colour ?? '#33383a';
  const lines = wrap(title, 13).slice(0, 4);
  const titleSvg = lines.map((l, i) => `<text x="22" y="${92 + i * 25}" font-size="19" font-family="Inter,Arial,sans-serif" font-weight="600" fill="#ecebe6">${esc(l)}</text>`).join('');
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="200" height="300" viewBox="0 0 200 300">
<rect width="200" height="300" fill="${bg}"/>
<text x="22" y="40" font-size="13" font-family="Inter,Arial,sans-serif" fill="#ecebe6">${esc(fandom?.name ?? '')}</text>
${titleSvg}
${patternSvg(seed)}
<text x="22" y="268" font-size="13" font-family="Inter,Arial,sans-serif" fill="#ecebe6">${esc(author)}</text>
<text x="22" y="286" font-size="13" font-family="Inter,Arial,sans-serif" fill="#ecebe6">${Math.round(words / 1000)}k words</text>
</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

function esc(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

function wrap(text: string, width: number): string[] {
  const words = text.split(' ');
  const lines: string[] = [];
  let line = '';
  for (const w of words) {
    if ((line + ' ' + w).trim().length > width && line) {
      lines.push(line);
      line = w;
    } else {
      line = (line + ' ' + w).trim();
    }
  }
  if (line) lines.push(line);
  return lines;
}

function buildStore(seeds: Seed[]): Stored[] {
  return seeds.map((s, i) => {
    const id = i + 1;
    const fandoms = s.fandoms.map((f) => FANDOMS.find((x) => x.id === f)!).filter(Boolean);
    const fandomRefs: FandomRef[] = fandoms.map(({ id: fid, name, colour }) => ({ id: fid, name, colour }));
    const cover = coverFor(s.title, s.author, fandoms[0], s.words, id);
    const chapterCount = Math.min(s.chapters, 40);
    const chapterList = Array.from({ length: chapterCount }, (_, c) => {
      const cuts = (id + c) % 3 === 0 ? 1 : 0;
      return {
        index: c + 1,
        title: CHAPTER_WORDS[(id + c) % CHAPTER_WORDS.length],
        words: Math.round(s.words / Math.max(1, s.chapters)) + ((id * 37 + c * 101) % 900) - 450,
        cuts,
        reviews: (id + c) % 5 === 0 ? 1 : 0,
      };
    });
    const passages: PassageItem[] = [];
    const cutCount = 2 + (id % 5);
    for (let k = 0; k < cutCount; k++) {
      const [kind, text] = CUT_TEXTS[(id + k) % CUT_TEXTS.length];
      const chapter = (k % Math.max(1, chapterCount)) + 1;
      passages.push({
        id: `c${k}`,
        fic_id: id,
        fic_title: s.title,
        chapter: `Chapter ${chapter}`,
        position: k % 2 === 0 ? 'start' : 'end',
        text,
        kind,
        why: WHY_BY_KIND[kind]?.[0] ?? ['Looks like a note'],
        guess: 'cut',
        state: 'cut',
        answered: true,
        before: 'The rain had stopped by the time the lamps were lit, and nobody on the quay said so.',
        after: 'Petra counted the boats twice and got the same number both times, which she did not like.',
      });
    }
    if (id % 4 === 0) {
      passages.push({
        id: 'k0',
        fic_id: id,
        fic_title: s.title,
        chapter: 'Chapter 2',
        position: 'other',
        text: KEEP_TEXTS[id % KEEP_TEXTS.length],
        kind: 'Translation',
        why: WHY_BY_KIND.Translation[0],
        guess: 'keep',
        state: 'kept',
        answered: true,
        before: null,
        after: null,
      });
    }
    const summary: FicSummary = {
      id,
      title: s.title,
      author: s.author,
      fandoms: fandomRefs,
      pairing: s.pairing,
      words: s.words,
      chapters: s.chapters,
      reading_status: s.reading,
      fic_status: s.status,
      site: s.site,
      review_count: 0,
      typos_unsure: 0,
      typos_new: 0,
      shelves: [id % 6 === 1 ? 'Comfort rereads' : '', id % 9 === 2 ? 'Long flights' : ''].filter(Boolean),
      series: SERIES_SEED[id] ?? [],
      added_at: new Date(Date.UTC(2026, 9, 1 + (id % 80))).toISOString(),
      cover,
      removed: s.removed ?? false,
      // A few fics show the new-chapter badge and the gone line, so both can be looked at in the browser.
      new_chapters: id % 7 === 3 ? 2 : 0,
      gone: id % 11 === 5,
      // Reading seeds start part way through, so the Continue line and the cover shelf have something to show.
      progress: s.reading === 'read' ? 1 : s.reading === 'reading' ? ((id * 13) % 80 + 10) / 100 : null,
      last_read_at: s.reading === 'read' || s.reading === 'reading' ? new Date(Date.UTC(2026, 11, 1 + (id % 25))).toISOString() : null,
    };
    const detail: FicDetail = {
      ...summary,
      summary:
        id % 7 === 0
          ? null
          : 'Two rival keepers are ordered to share one lighthouse for the winter. One wants the job, the other wants whatever the last keeper hid there.',
      source_url: s.site === 'ao3' ? `https://archiveofourown.org/works/${10000000 + id}` : s.site === 'ffnet' ? `https://www.fanfiction.net/s/${14000000 + id}` : null,
      rating: 'Teen',
      language: 'English',
      characters: s.pairing ? s.pairing.split(' / ') : [],
      tags: ['Slow burn', 'Invented setting'],
      published: 'Oct 3, 2026',
      updated: 'Nov 14, 2026',
      chapter_list: chapterList,
      cut_count: passages.filter((p) => p.state === 'cut').length,
      translation_count: passages.filter((p) => p.state === 'kept').length,
      problems: id % 11 === 0 ? ['Chapter 4 has two headings with the same name.'] : [],
    };
    return { summary, detail, passages };
  });
}

// Review items: six unsure parts, invented text, some with a guess and some without.
// Three parts of one series, one of another.
const SERIES_SEED: Record<number, SeriesPart[]> = {
  4: [{ number: '77', name: 'Harbour Lights', part: 1 }],
  9: [{ number: '77', name: 'Harbour Lights', part: 2 }],
  2: [{ number: '77', name: 'Harbour Lights', part: 4 }],
  6: [{ number: null, name: 'The Salt Road', part: 1 }],
};

const REVIEW_SEED: { fic: number; chapter: string; position: PassageItem['position']; text: string; kind: string; guess: Decision | null; before: string | null; after: string | null }[] = [
  { fic: 1, chapter: 'Chapter 9', position: 'start', text: 'Previously: Ines found the ledger under the stairs, and Marlow lied about who put it there.', kind: 'Recap', guess: 'cut', before: 'The stairs creaked under her weight, which was the first honest sound in the house since Tuesday.', after: 'Marlow said nothing for a long time, then asked for tea.' },
  { fic: 9, chapter: 'Chapter 22', position: 'end', text: 'I wrote this one at four in the morning and I am not sorry.', kind: "Author's note", guess: 'cut', before: 'The last of the ferries left the harbour without them, and the rope went slack.', after: null },
  { fic: 4, chapter: 'Chapter 31', position: 'start', text: 'To whoever finds this: the north gate was already open when we arrived.', kind: 'Letter in the story', guess: null, before: null, after: 'Nobody in the garrison would say who had left it that way.' },
  { fic: 3, chapter: 'Chapter 3', position: 'start', text: 'Three weeks later. Thank you all for waiting.', kind: 'Time skip', guess: 'cut', before: 'The fever broke on the ninth night, and Wren slept through until noon.', after: 'The orchard had flowered in the meantime, which nobody had expected.' },
  { fic: 11, chapter: 'Chapter 18', position: 'end', text: 'And that was the last good day any of them had.', kind: 'Narration after a divider', guess: 'keep', before: 'They walked back along the wall without speaking, the bell sounding behind them.', after: null },
  { fic: 5, chapter: 'Chapter 6', position: 'end', text: '"Bonne nuit, mon capitaine" means "Good night, my captain."', kind: 'Translation', guess: 'keep', before: 'Sol said it to the empty deck, quietly, the way she said most things.', after: null },
];

function reviewItems(store: Stored[]): PassageItem[] {
  return REVIEW_SEED.map((r, i) => {
    const fic = store[r.fic - 1];
    return {
      id: `r${i}`,
      fic_id: fic.summary.id,
      fic_title: fic.summary.title,
      chapter: r.chapter,
      position: r.position,
      text: r.text,
      kind: r.kind,
      why: WHY_BY_KIND[r.kind]?.[0] ?? ['Could be the author talking, or part of the story'],
      guess: r.guess,
      state: 'review',
      answered: false,
      before: r.before,
      after: r.after,
    };
  });
}

// Typos: a few invented fixes of every kind, on the first fics. sure fixes are applied at once; unsure ones wait for an
// answer. The words are made up (no text from a real fic).
interface FixSeed {
  fic: number;
  kind: FixKind;
  sure: boolean;
  state: FixState;
  answered: boolean;
  chapter: string;
  old: string;
  new: string;
  before: string;
  after: string;
}
const FIX_SEED: FixSeed[] = [
  { fic: 1, kind: 'doubled', sure: true, state: 'fixed', answered: false, chapter: 'Chapter 2', old: 'the the', new: 'the', before: 'Mara carried the lantern down to the the quay before anyone woke.', after: 'Nobody asked her where she had been.' },
  { fic: 1, kind: 'stuck', sure: true, state: 'fixed', answered: false, chapter: 'Chapter 4', old: 'offthe', new: 'off the', before: 'Quay pushed the boat offthe sand with one foot.', after: 'The tide did the rest.' },
  { fic: 1, kind: 'spacing', sure: true, state: 'fixed', answered: false, chapter: 'Chapter 5', old: 'boats .', new: 'boats.', before: 'Three boats were tied up under the wall', after: 'and none of them had lamps lit.' },
  { fic: 1, kind: 'misspelt', sure: true, state: 'undone', answered: true, chapter: 'Chapter 6', old: 'recieve', new: 'receive', before: 'Ines asked the harbour clerk to recieve the ledger.', after: 'He said he would think about it.' },
  { fic: 1, kind: 'spelling', sure: false, state: 'unsure', answered: false, chapter: 'Chapter 7', old: 'grey', new: 'gray', before: 'The sky over the quay was grey and low.', after: 'Sol wrote the hour down anyway.' },
  { fic: 2, kind: 'stuck', sure: false, state: 'unsure', answered: false, chapter: 'Chapter 3', old: 'lanternto', new: 'lantern to', before: 'Brandt went back for the lanternto and forgot the rope.', after: 'Wren laughed at him from the boathouse door.' },
  { fic: 2, kind: 'misspelt', sure: true, state: 'fixed', answered: false, chapter: 'Chapter 8', old: 'definately', new: 'definitely', before: 'It was definately the same bell as before.', after: 'Nobody rang it twice.' },
  { fic: 3, kind: 'doubled', sure: true, state: 'fixed', answered: false, chapter: 'Chapter 1', old: 'was was', new: 'was', before: 'The ferry was was late again, and the wind had turned.', after: 'Marlow counted the crates twice.' },
  { fic: 4, kind: 'spacing', sure: true, state: 'fixed', answered: true, chapter: 'Chapter 2', old: 'the  lamp', new: 'the lamp', before: 'Ila set the  lamp on the rail and went below.', after: 'Nobody came up until morning.' },
];

// The mock library. Each call to createMockBackend starts fresh, so tests do not share state.
export function createMockBackend(): Backend {
  const store = buildStore(emptyLibrary() ? [] : fixtureSeeds());
  let fandoms: Fandom[] = FANDOMS.map((f) => ({ ...f }));
  const review = emptyLibrary() ? [] : reviewItems(store);
  const listeners = new Set<() => void>();
  const rechecks = new Set<(p: { done: number; total: number }) => void>();
  // Plays a recheck of the sample library, a fic at a time.
  const recheck = () => {
    const total = 42;
    const step = (done: number) => {
      for (const cb of rechecks) cb(done > total ? { done: 0, total: 0 } : { done, total });
      if (done <= total) setTimeout(() => step(done + 1), 120);
    };
    step(0);
  };
  const importListeners = new Set<(p: ImportProgress) => void>();
  // Each answer or batch of answers is one step; a step is the list of functions that put its parts back.
  const undo: (() => void)[][] = [];
  // The typo fixes of every fic, and the person's own edits in the reader (kind "mine").
  const fixes: FixItem[] = FIX_SEED.map((f, i) => ({
    key: `t:fx${i}`,
    fic_id: f.fic,
    fic_title: store[f.fic - 1]?.summary.title ?? '',
    chapter: f.chapter,
    kind: f.kind,
    state: f.state,
    sure: f.sure,
    answered: f.answered,
    old: f.old,
    new: f.new,
    before: `${f.before} `,
    after: ` ${f.after}`,
    places: 1,
  }));
  // Words in Canadian spelling, one line per fic.
  let canadian = true;
  fixes.push(
    ...[214, 38, 9].map((places, i) => ({
      key: 't:ca', fic_id: i + 1, fic_title: store[i]?.summary.title ?? '', chapter: '', kind: 'canadian' as const, state: 'fixed' as const,
      sure: true, answered: false, old: '', new: '', before: '', after: '', places,
    })),
  );
  // The person's edits, in order. The reader serves the text with them applied.
  let edits: MockEdit[] = [];
  let nextEdit = 1;
  const mockEdit = (ficId: number, everywhere: boolean, old: string, next: string, places: number): MockEdit => ({
    key: `e${nextEdit++}`,
    fic_id: ficId,
    fic_title: byId(ficId).summary.title,
    chapter: 'Chapter 1',
    kind: 'mine',
    state: 'fixed',
    sure: true,
    answered: false,
    old,
    new: next,
    before: '',
    after: '',
    places,
    everywhere,
  });
  // The chapter text as the reader gets it: the mock's text with the person's edits applied, in order.
  const editedText = (ficId: number, html: string): string => {
    let out = html;
    for (const e of edits) {
      if (e.fic_id !== ficId) continue;
      if (e.everywhere) {
        out = out.replace(new RegExp(`(?<![\\p{L}\\p{N}])${escapeRe(e.old)}(?![\\p{L}\\p{N}])`, 'gu'), e.new);
      } else {
        // A deletion can be several paragraphs.
        for (const line of e.old.split('\n')) out = out.replace(line, e.new);
      }
    }
    return out;
  };
  // How many places a word is in the fic's text now, counted in every chapter.
  const countWord = async (ficId: number, word: string): Promise<number> => {
    const chapters = byId(ficId).detail.chapters;
    let total = 0;
    for (let c = 0; c < Math.min(chapters, 40); c += 1) {
      const text = plainText(await reader.readerChapter(ficId, c));
      total += (text.match(new RegExp(`(?<![\\p{L}\\p{N}])${escapeRe(word)}(?![\\p{L}\\p{N}])`, 'gu')) ?? []).length;
    }
    return total;
  };
  // The sentence and the word around a place in a block, as the backend gives them.
  const sentenceAt = async (ficId: number, spot: SpotPlace): Promise<SentenceAt | null> => {
    const html = await reader.readerChapter(ficId, spot.chapter);
    const doc = new DOMParser().parseFromString(html, 'text/html');
    const block = doc.querySelector(`[data-b="${spot.block}"]`);
    const cps = Array.from(block?.textContent ?? '');
    if (cps.length === 0) return null;
    const at = Math.min(Math.max(0, spot.char), cps.length - 1);
    const isWord = (ch: string) => /[\p{L}\p{N}'’-]/u.test(ch);
    let ws = at;
    while (ws > 0 && isWord(cps[ws - 1])) ws -= 1;
    let we = at;
    while (we < cps.length && isWord(cps[we])) we += 1;
    if (we === ws) return null;
    let start = at;
    while (start > 0 && !/[.!?]/.test(cps[start - 1])) start -= 1;
    let end = at;
    while (end < cps.length && !/[.!?]/.test(cps[end])) end += 1;
    if (end < cps.length) end += 1;
    const lead = cps.slice(start, end).findIndex((ch) => !/\s/.test(ch));
    const from = start + Math.max(0, lead);
    const sentence = cps.slice(from, end).join('').trimEnd();
    return { sentence, word: cps.slice(ws, we).join(''), word_start: ws - from };
  };
  let nextJob = 1;
  const cancelled = new Set<number>();
  const newerCopies = new Map<string, { fic_id: number; new_chapters: number }>();
  // Fetching: the pages each fake fic has saved so far, and the one page the site window shows.
  const saved = new Map<string, number>();
  const site = { url: null as string | null, reads: 0 };
  const known = (key: string) =>
    key === 'ao3-103' ? { fic_id: store[0].summary.id, title: store[0].summary.title, removed: false } : null;

  // Passages for one fic: the stored cuts plus review items already answered.
  const passagesOf = (ficId: number): PassageItem[] => [
    ...byId(ficId).passages,
    ...review.filter((r) => r.fic_id === ficId && r.state !== 'review'),
  ];

  const byId = (id: number): Stored => {
    const s = store.find((x) => x.summary.id === id);
    if (!s) throw new Error('That fic is not in the library any more.');
    return s;
  };

  const recount = () => {
    for (const s of store) {
      const id = s.summary.id;
      const pending = review.filter((r) => r.fic_id === id && r.state === 'review').length;
      const all = passagesOf(id);
      s.summary.review_count = pending;
      s.detail.review_count = pending;
      const mine = fixes.filter((f) => f.fic_id === id);
      s.summary.typos_unsure = mine.filter((f) => f.state === 'unsure' && !f.answered).length;
      s.summary.typos_new = mine.filter((f) => f.sure && f.state === 'fixed' && !f.answered).length;
      s.detail.typos_unsure = s.summary.typos_unsure;
      s.detail.typos_new = s.summary.typos_new;
      s.detail.cut_count = all.filter((p) => p.state === 'cut').length;
      s.detail.translation_count = all.filter((p) => p.state === 'kept').length;
    }
  };

  // Fandom and detail values are recomputed from the store, so a rename or a removal shows everywhere.
  const fandomRows = (): FandomRow[] =>
    fandoms
      .map((f) => ({ ...f, fics: store.filter((s) => !s.summary.removed && s.summary.fandoms.some((x) => x.id === f.id)).length, merged: (mergedInto.get(f.id) ?? []).map((m) => m.fandom.name) }))
      .filter((f) => f.fics > 0);
  // The fandoms shown under another one, with the fics each had, so that a merge can be taken apart.
  const mergedInto = new Map<number, { fandom: Fandom; fics: number[] }[]>();

  const syncFandomRefs = () => {
    for (const s of store) {
      s.summary.fandoms = s.summary.fandoms.map((x) => {
        const f = fandoms.find((ff) => ff.id === x.id);
        return f ? { id: f.id, name: f.name, colour: f.colour } : x;
      });
      s.detail.fandoms = s.summary.fandoms;
    }
  };

  const emitLibrary = () => {
    recount();
    for (const cb of listeners) cb();
  };

  // Records how each item was before, so undo can put it back.
  const snapshot = (items: ItemRef[]): (() => void)[] => {
    const out: (() => void)[] = [];
    for (const ref of items) {
      const ridx = review.findIndex((x) => x.fic_id === ref.fic_id && x.id === ref.id);
      if (ridx >= 0) {
        const prev = review[ridx];
        out.push(() => {
          review[ridx] = prev;
        });
        continue;
      }
      const s = byId(ref.fic_id);
      const pidx = s.passages.findIndex((x) => x.id === ref.id);
      if (pidx >= 0) {
        const prev = s.passages[pidx];
        out.push(() => {
          s.passages[pidx] = prev;
        });
      }
    }
    return out;
  };

  const setState = (ref: ItemRef, decision: Decision) => {
    const state = decision === 'cut' ? 'cut' : 'kept';
    const ridx = review.findIndex((r) => r.fic_id === ref.fic_id && r.id === ref.id);
    if (ridx >= 0) {
      review[ridx] = { ...review[ridx], state, answered: true };
      return;
    }
    const s = byId(ref.fic_id);
    const pidx = s.passages.findIndex((p) => p.id === ref.id);
    if (pidx >= 0) s.passages[pidx] = { ...s.passages[pidx], state };
  };

  const listen = createMockListen((id) => byId(id).summary.title);
  const reader = createMockReader({
    find: (id) => {
      const s = byId(id);
      return { summary: s.summary, detail: s.detail };
    },
    changed: () => emitLibrary(),
  });

  const current = createMockCurrent({
    ficsForChecks: () =>
      store.map((st) => ({
        id: st.summary.id,
        title: st.summary.title,
        site: st.summary.site,
        ongoing: st.summary.fic_status === 'ongoing',
        url: st.summary.site === 'ao3' ? `https://archiveofourown.org/works/${st.summary.id}` : `https://www.fanfiction.net/s/${st.summary.id}/${st.summary.chapters}/`,
      })),
    addChapters: (id, n) => {
      const st = store.find((x) => x.summary.id === id);
      if (!st) return;
      st.summary.chapters += n;
      st.summary.new_chapters += n;
      st.detail.chapters = st.summary.chapters;
    },
    pdfToFic: () => 0,
    changed: () => emitLibrary(),
  });

  let searching = 0;
  const searchListeners = new Set<(f: SearchFound) => void>();
  return {
    async listFics() {
      recount();
      return store.map((s) => ({ ...s.summary, fandoms: [...s.summary.fandoms] }));
    },
    async getFic(id) {
      recount();
      const s = byId(id);
      return { ...s.detail, fandoms: [...s.detail.fandoms], chapter_list: [...s.detail.chapter_list] };
    },
    async updateFic(id, patch: FicPatch) {
      const s = byId(id);
      if (patch.title !== undefined) s.summary.title = s.detail.title = patch.title;
      if (patch.author !== undefined) s.summary.author = s.detail.author = patch.author;
      if (patch.pairing !== undefined) s.summary.pairing = s.detail.pairing = patch.pairing;
      if (patch.reading_status !== undefined) s.summary.reading_status = s.detail.reading_status = patch.reading_status;
      if (patch.fic_status !== undefined) s.summary.fic_status = s.detail.fic_status = patch.fic_status;
      if (patch.summary !== undefined) s.detail.summary = patch.summary;
      if (patch.series) s.summary.series = s.detail.series = patch.series;
      if (patch.source) {
        s.summary.site = s.detail.site = siteOfLink(patch.source.url ?? '') ?? patch.source.site;
        s.detail.source_url = patch.source.url;
      }
      if (patch.fandoms !== undefined) {
        for (const name of patch.fandoms) {
          if (!fandoms.some((f) => f.name.toLowerCase() === name.toLowerCase())) fandoms.push({ id: Math.max(...fandoms.map((f) => f.id), 100) + 1, name, colour: '#35424f' });
        }
        const refs = patch.fandoms
          .map((name) => fandoms.find((f) => f.name.toLowerCase() === name.toLowerCase()))
          .filter((f): f is Fandom => Boolean(f))
          .map(({ id: fid, name, colour }) => ({ id: fid, name, colour }));
        s.summary.fandoms = s.detail.fandoms = refs;
      }
      emitLibrary();
      return this.getFic(id);
    },
    async setReadingStatus(ids, status) {
      for (const id of ids) {
        byId(id).summary.reading_status = status;
        byId(id).detail.reading_status = status;
      }
      emitLibrary();
    },
    async removeFic(id) {
      byId(id).summary.removed = true;
      byId(id).detail.removed = true;
      emitLibrary();
    },
    async shelve(ids, shelf, on) {
      for (const id of ids) {
        const s = byId(id);
        const rest = s.summary.shelves.filter((x) => x !== shelf);
        s.summary.shelves = s.detail.shelves = on ? [...rest, shelf].sort() : rest;
      }
      emitLibrary();
    },
    async renameShelf(from, to) {
      for (const s of store) {
        if (!s.summary.shelves.includes(from)) continue;
        const rest = s.summary.shelves.filter((x) => x !== from && x !== to);
        s.summary.shelves = s.detail.shelves = (to ? [...rest, to] : rest).sort();
      }
      emitLibrary();
    },
    async searchAll(query, run) {
      searching = run;
      const q = query.trim().toLowerCase();
      let done = 0;
      for (const { summary: f } of store.filter((s) => !s.summary.removed)) {
        await new Promise((r) => setTimeout(r, 12));
        if (searching !== run) return;
        done += 1;
        const hits = q ? (await this.readerSearch(f.id, query)).hits : [];
        const found = hits.length > 0 ? { fic_id: f.id, count: hits.length, hits: hits.slice(0, 3), titles: hits.slice(0, 3).map((h) => `Chapter ${h.chapter + 1}`) } : null;
        if (found || done % 10 === 0) searchListeners.forEach((cb) => cb({ run, done, found }));
      }
    },
    async onSearchFound(cb) {
      searchListeners.add(cb);
      return () => void searchListeners.delete(cb);
    },
    async deleteFic(id) {
      byId(id);
      store.splice(store.findIndex((s) => s.summary.id === id), 1);
      emitLibrary();
    },
    async putBackFic(id) {
      byId(id).summary.removed = false;
      byId(id).detail.removed = false;
      emitLibrary();
    },
    async listReview(ficId) {
      return review.filter((r) => r.state === 'review' && (ficId === undefined || r.fic_id === ficId)).map((r) => ({ ...r }));
    },
    async listCuts(ficId) {
      return passagesOf(ficId).map((p) => ({ ...p }));
    },
    async answerEach(picks) {
      for (const { decision, ...ref } of picks) {
        const batch = snapshot([ref]);
        setState(ref, decision);
        if (batch.length) undo.push(batch);
      }
      emitLibrary();
    },
    async answer(items, decision) {
      const batch = snapshot(items);
      for (const ref of items) setState(ref, decision);
      if (batch.length) undo.push(batch);
      emitLibrary();
    },
    async fixesList(ficId) {
      const typos = fixes.filter((f) => (ficId === undefined || f.fic_id === ficId) && (canadian || f.kind !== 'canadian'));
      const mine = edits.filter((e) => ficId === undefined || e.fic_id === ficId);
      return [...typos, ...mine.map(({ everywhere: _everywhere, ...e }) => e)].map((f) => ({ ...f }));
    },
    async fixesAnswer(items: FixRef[], apply: boolean) {
      const batch: (() => void)[] = [];
      for (const ref of items) {
        const f = [...fixes, ...edits].find((x) => x.fic_id === ref.fic_id && x.key === ref.key);
        if (!f) continue;
        const prev = { ...f };
        batch.push(() => Object.assign(f, prev));
        f.answered = true;
        f.state = apply ? 'fixed' : 'undone';
      }
      if (batch.length) undo.push(batch);
      emitLibrary();
    },
    async editSentenceAt(ficId, spot: SpotPlace): Promise<SentenceAt> {
      byId(ficId);
      const at = await sentenceAt(ficId, spot);
      if (!at) throw new Error('There is no word at that place.');
      return at;
    },
    async editSave(ficId, _spot: SpotPlace, sentenceOld, sentenceNew): Promise<EditSaved> {
      byId(ficId);
      if (sentenceOld === sentenceNew) return { changed: false, offer: null };
      edits.push({ ...mockEdit(ficId, false, sentenceOld, sentenceNew, 1) });
      // A single word split or joined (the same word in other places): offer to change those too.
      const a = sentenceOld.split(' ');
      const b = sentenceNew.split(' ');
      let p = 0;
      while (p < a.length && p < b.length && a[p] === b[p]) p += 1;
      let q = 0;
      while (q < a.length - p && q < b.length - p && a[a.length - 1 - q] === b[b.length - 1 - q]) q += 1;
      const oldMid = a.slice(p, a.length - q);
      const newMid = b.slice(p, b.length - q);
      let offer: EditOffer | null = null;
      if (oldMid.length === 1 && newMid.length >= 1 && newMid.length <= 2) {
        const places = await countWord(ficId, oldMid[0]);
        if (places > 0) offer = { old: oldMid[0], new: newMid.join(' '), places };
      }
      emitLibrary();
      return { changed: true, offer };
    },
    async editEverywhere(ficId, old, next) {
      byId(ficId);
      const places = await countWord(ficId, old);
      edits.push({ ...mockEdit(ficId, true, old, next, places) });
      emitLibrary();
      return places;
    },
    async spelling() {
      return canadian;
    },
    async spellingSet(on) {
      canadian = on;
      emitLibrary();
      recheck();
    },
    async fixEdit(ficId, key, line, text) {
      const f = fixes.find((x) => x.fic_id === ficId && x.key === key);
      if (!f) throw new Error('That line has changed.');
      const prev = { ...f };
      undo.push([() => Object.assign(f, prev)]);
      f.answered = true;
      f.state = f.state === 'fixed' ? 'fixed' : 'undone';
      const edit = { ...mockEdit(ficId, false, line, text, 1), answered: true };
      edits.push(edit);
      emitLibrary();
      return edit.key;
    },
    async editCut(ficId, span) {
      const doc = new DOMParser().parseFromString(editedText(ficId, await reader.readerChapter(ficId, span.chapter)), 'text/html');
      const parts: string[] = [];
      for (let b = span.block; b <= span.end_block; b += 1) {
        const cps = Array.from(doc.querySelector(`[data-b="${b}"]`)?.textContent ?? '');
        const part = cps.slice(b === span.block ? span.char : 0, b === span.end_block ? span.end_char : undefined).join('');
        if (part.trim()) parts.push(part.trim());
      }
      if (parts.length === 0) throw new Error('There is no text to delete there.');
      const edit = mockEdit(ficId, false, parts.join('\n'), '', 1);
      edits.push(edit);
      emitLibrary();
      return edit.key;
    },
    async editRemove(ficId, id) {
      edits = edits.filter((e) => !(e.fic_id === ficId && e.key === id));
      emitLibrary();
    },
    async acceptGuesses(items) {
      // Each item takes its own guess. An item with no guess is left for a person to decide.
      const decided = items
        .map((ref) => ({ ref, guess: review.find((x) => x.fic_id === ref.fic_id && x.id === ref.id)?.guess ?? null }))
        .filter((d): d is { ref: ItemRef; guess: Decision } => d.guess !== null);
      const batch = snapshot(decided.map((d) => d.ref));
      for (const d of decided) setState(d.ref, d.guess);
      if (batch.length) undo.push(batch);
      emitLibrary();
    },
    async undoLastAnswer() {
      const batch = undo.pop();
      if (!batch) return false;
      for (const put of batch.reverse()) put();
      emitLibrary();
      return true;
    },
    async listFandoms() {
      return fandomRows();
    },
    async setFandomColour(id, colour) {
      const f = fandoms.find((x) => x.id === id);
      if (!f) throw new Error('That fandom is not in the library any more.');
      f.colour = colour;
      syncFandomRefs();
      emitLibrary();
    },
    async renameFandom(id, name) {
      const clean = name.trim();
      const existing = fandoms.find((x) => x.id !== id && x.name.toLowerCase() === clean.toLowerCase());
      if (existing) {
        // Merge: every fic that had this fandom now has the existing one, and the old row goes.
        for (const s of store) {
          s.summary.fandoms = s.summary.fandoms.map((x) => (x.id === id ? { id: existing.id, name: existing.name, colour: existing.colour } : x));
          s.summary.fandoms = s.summary.fandoms.filter((x, i, arr) => arr.findIndex((y) => y.id === x.id) === i);
        }
        fandoms = fandoms.filter((x) => x.id !== id);
      } else {
        const f = fandoms.find((x) => x.id === id);
        if (!f) throw new Error('That fandom is not in the library any more.');
        f.name = clean;
        syncFandomRefs();
      }
      emitLibrary();
      return fandomRows();
    },
    async mergeFandoms(ids, name) {
      const clean = name.trim();
      const parts = fandoms.filter((f) => ids.includes(f.id));
      let target = fandoms.find((f) => f.name.toLowerCase() === clean.toLowerCase());
      if (!target) {
        target = { id: Math.max(...fandoms.map((f) => f.id), 100) + 1, name: clean, colour: parts[0]?.colour ?? '#35424f' };
        fandoms.push(target);
      }
      const into = target;
      const list = mergedInto.get(into.id) ?? [];
      for (const part of parts.filter((f) => f.id !== into.id)) {
        const has = store.filter((s) => s.summary.fandoms.some((x) => x.id === part.id));
        for (const s of has) {
          s.summary.fandoms = s.summary.fandoms.map((x) => (x.id === part.id ? into : x)).filter((x, i, arr) => arr.findIndex((y) => y.id === x.id) === i);
          s.detail.fandoms = s.summary.fandoms;
        }
        list.push({ fandom: part, fics: has.map((s) => s.summary.id) }, ...(mergedInto.get(part.id) ?? []));
        mergedInto.delete(part.id);
        fandoms = fandoms.filter((f) => f.id !== part.id);
      }
      mergedInto.set(into.id, list);
      emitLibrary();
      return fandomRows();
    },
    async unmergeFandom(name) {
      for (const [id, list] of mergedInto) {
        const m = list.find((x) => x.fandom.name === name);
        if (!m) continue;
        fandoms.push(m.fandom);
        for (const s of store.filter((x) => m.fics.includes(x.summary.id))) {
          s.summary.fandoms = s.summary.fandoms.map((x) => (x.id === id ? m.fandom : x));
          s.detail.fandoms = s.summary.fandoms;
        }
        mergedInto.set(id, list.filter((x) => x !== m));
      }
      emitLibrary();
      return fandomRows();
    },
    async importPaths(paths) {
      const job = nextJob++;
      const total = paths.length;
      const results: ImportOutcome[] = [];
      // Every outcome kind appears in a run, so the summary can be checked against each one.
      const kinds: ImportOutcome['kind'][] = ['added', 'added', 'already_here', 'pdf_queued', 'newer_copy', 'failed', 'pdf_no_link', 'added'];
      let done = 0;
      const emit = (current: string | null, finished: boolean) => {
        const p: ImportProgress = { job, done, total, current, finished, results: [...results] };
        for (const cb of importListeners) cb(p);
      };
      const step = () => {
        if (cancelled.has(job)) {
          emit(null, true);
          emitLibrary();
          return;
        }
        if (done >= total) {
          emit(null, true);
          emitLibrary();
          return;
        }
        const name = paths[done];
        // A fetched fic's EPUB is named for its key, so its outcome follows its fixture. Only a fic already here gets a
        // newer copy when it is checked.
        const fetchedKey = name.startsWith('fetched/') ? name.slice('fetched/'.length).replace(/\.epub$/, '') : null;
        const kind = fetchedKey ? (fetchedKey === 'ao3-103' ? 'newer_copy' : 'added') : kinds[done % kinds.length];
        const fic = store[(done * 3) % store.length];
        let outcome: ImportOutcome;
        if (fetchedKey && kind === 'added') {
          const fixture = FETCH_FIXTURES[fetchedKey];
          outcome = { kind, fic_id: 900 + done, title: fixture.title, cut: 2, review: 0 };
        } else if (fetchedKey && kind === 'newer_copy') {
          const token = `token-${job}-${done}`;
          newerCopies.set(token, { fic_id: fic.summary.id, new_chapters: fic.summary.chapters + 2 });
          outcome = { kind, fic_id: fic.summary.id, title: fic.summary.title, token, old_chapters: fic.summary.chapters, new_chapters: fic.summary.chapters + 2 };
        } else if (kind === 'added') {
          outcome = { kind, fic_id: fic.summary.id, title: fic.summary.title, cut: 2 + (done % 4), review: done % 3 };
        } else if (kind === 'already_here') {
          outcome = { kind, fic_id: fic.summary.id, title: fic.summary.title };
        } else if (kind === 'newer_copy') {
          const token = `token-${job}-${done}`;
          newerCopies.set(token, { fic_id: fic.summary.id, new_chapters: fic.summary.chapters + 2 });
          outcome = { kind, fic_id: fic.summary.id, title: fic.summary.title, token, old_chapters: fic.summary.chapters, new_chapters: fic.summary.chapters + 2 };
        } else if (kind === 'pdf_queued') {
          outcome = { kind, file: name, title: fic.summary.title, site: 'ffnet' };
        } else if (kind === 'pdf_no_link') {
          outcome = { kind, file: name, token: `token-pdf-${job}-${done}`, title: name.replace(/\.pdf$/i, '') };
          current.noLinkPdf(outcome.token, outcome.title);
        } else if (kind === 'failed') {
          outcome = { kind: 'failed', name, reason: 'This file could not be read. It may be damaged or not an EPUB.' };
        } else {
          outcome = { kind: 'failed', name, reason: 'This file could not be read. It may be damaged or not an EPUB.' };
        }
        results.push(outcome);
        done += 1;
        emit(done < total ? paths[done] : null, false);
        setTimeout(step, 180);
      };
      setTimeout(step, 120);
      return job;
    },
    async cancelImport(job) {
      cancelled.add(job);
    },
    async useNewerCopy(token) {
      const c = newerCopies.get(token);
      if (!c) throw new Error('That copy is no longer waiting. Add the file again.');
      const s = byId(c.fic_id);
      s.summary.chapters = s.detail.chapters = c.new_chapters;
      newerCopies.delete(token);
      emitLibrary();
    },
    async discardNewerCopy(token) {
      newerCopies.delete(token);
    },
    async saveCopy(id) {
      byId(id);
      return true;
    },
    async exportAnswers() {
      return true;
    },
    async shareFic(id) {
      byId(id);
    },
    async openFic(id) {
      byId(id);
    },
    async openSource(id) {
      const s = byId(id);
      if (!s.detail.source_url) throw new Error('This fic has no web page saved.');
    },
    async onImportProgress(cb) {
      importListeners.add(cb);
      return () => {
        importListeners.delete(cb);
      };
    },
    async onLibraryChanged(cb) {
      listeners.add(cb);
      return () => {
        listeners.delete(cb);
      };
    },
    async onRecheck(cb) {
      rechecks.add(cb);
      return () => {
        rechecks.delete(cb);
      };
    },
    async pickFiles() {
      return Array.from({ length: 12 }, (_, i) => `Sample file ${String(i + 1).padStart(2, '0')}.epub`);
    },
    async pickFolder() {
      return ['Sample library folder'];
    },
    async onFileDrop() {
      // The browser drop comes from the window's own drag events in the Add fics sheet, not from this backend.
      return () => {};
    },
    assetUrl: (path) => path,

    async parseLinks(text): Promise<LinkView[]> {
      return findLinks(text).map((l) => ({ ...l, known: known(l.key) }));
    },
    async fetchBegin(url): Promise<FetchStep> {
      const link = findLinks(url)[0];
      if (!link) throw new Error('That is not an AO3 or FF.net fic link.');
      const fixture = FETCH_FIXTURES[link.key];
      if (!fixture) throw new Error('That fic is not in the mock site.');
      const done = saved.get(link.key) ?? 0;
      return {
        key: link.key,
        site: link.site,
        title: known(link.key)?.title ?? fixture.title,
        done,
        total: link.site === 'ffnet' ? fixture.pages : null,
        next_url: pageUrl(link.key, done + 1),
        wait_ms: link.site === 'ffnet' ? 300 : 0,
        finished: null,
      };
    },
    async fetchPage(key, pageAddress, html): Promise<FetchStep> {
      const fixture = FETCH_FIXTURES[key];
      if (!fixture || !pageAddress || !html) throw new Error('That page is not for this fic.');
      if (fixture.empty) throw new Error('This fic came back with no story text. Try again later.');
      const done = (saved.get(key) ?? 0) + 1;
      const link = findLinks(pageAddress)[0];
      if (!link || link.key !== key) throw new Error('That page is not for this fic.');
      if (done >= fixture.pages) {
        saved.delete(key);
        return { key, site: link.site, title: fixture.title, done, total: fixture.pages, next_url: null, wait_ms: 0, finished: `fetched/${key}.epub` };
      }
      saved.set(key, done);
      return {
        key,
        site: link.site,
        title: fixture.title,
        done,
        total: link.site === 'ffnet' ? fixture.pages : null,
        next_url: pageUrl(key, done + 1),
        wait_ms: link.site === 'ffnet' ? 300 : 0,
        finished: null,
      };
    },
    async readList(_html, page) {
      const number = /\/series\/(\d+)/.exec(page)?.[1];
      if (number) {
        const items = [1, 2, 3, 4, 5].map((part): ListedFic => {
          const s = store.find((x) => x.summary.series.some((p) => p.number === number && p.part === part))?.summary;
          return { key: `ao3-${7000 + part}`, url: `https://archiveofourown.org/works/${7000 + part}`, title: s?.title ?? `Lantern ${part}`, author: 'quay_reader', fandoms: ['Tidewatch'], pairing: null, words: 4000 * part, known: s ? { fic_id: s.id, title: s.title, removed: false } : null };
        });
        return { name: 'Harbour Lights', items, next: null, total: 5, others: 0 };
      }
      // Three pages of invented fics, some of them in the library.
      const n = Number(/[?&](?:page|p)=(\d+)/.exec(page)?.[1] ?? 1);
      const ao3 = page.includes('archiveofourown');
      const items = Array.from({ length: 20 }, (_, i): ListedFic => {
        const at = (n - 1) * 20 + i;
        const s = store[at % store.length].summary;
        const mine = at % 5 === 0;
        const id = 5000 + at;
        return {
          key: ao3 ? `ao3-${id}` : `ffnet-${id}`,
          url: ao3 ? `https://archiveofourown.org/works/${id}` : `https://www.fanfiction.net/s/${id}/1/`,
          title: mine ? s.title : `${['Lamp', 'Harbour', 'Ledger', 'Orchard'][at % 4]} ${['Count', 'Weather', 'Winter', 'Bell', 'Letters'][at % 5]} ${at}`,
          author: s.author,
          fandoms: s.fandoms.map((f) => f.name),
          pairing: ao3 ? s.pairing : null,
          words: ao3 ? 900 + at * 3100 : null,
          known: mine ? { fic_id: s.id, title: s.title, removed: false } : null,
        };
      });
      return { items, next: n < 3 ? `${page.split('?')[0]}?${ao3 ? 'page' : 'p'}=${n + 1}` : null, total: ao3 ? 62 : null, others: n === 2 ? 2 : 0 };
    },
    async wantedAdd(fics) {
      return fics.length;
    },
    async readSummary() {
      return { summary: 'A made up summary, found on the page.', author_url: null };
    },

    async fetchDrop(key) {
      saved.delete(key);
    },
    site: mockSite(site),
    async onLinksShared() {
      return () => {};
    },
    ...current,
    ...reader,
    readerChapter: async (id, chapter) => editedText(id, await reader.readerChapter(id, chapter)),
    listenShell: async () => listen,
    ...createMockSync({
      ficSummary: (id) => {
        const s = store.find((x) => x.summary.id === id);
        return s ? { title: s.summary.title, author: s.summary.author } : null;
      },
      removeHere: (id) => {
        const s = store.find((x) => x.summary.id === id);
        if (!s) return;
        s.summary.removed = true;
        s.detail.removed = true;
        emitLibrary();
      },
    }),
  };
}

// Text of an HTML chapter with its tags taken out, for counting words.
function plainText(html: string): string {
  return new DOMParser().parseFromString(html, 'text/html').body.textContent ?? '';
}
function escapeRe(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

// Fake fics on a fake site. Each key is an invented work or story: pages is how many pages it has; check is how many
// reads show a human check first; empty and missing make the page fail or vanish.
interface Fixture {
  title: string;
  pages: number;
  check?: number;
  empty?: boolean;
  missing?: boolean;
}
const FETCH_FIXTURES: Record<string, Fixture> = {
  'ao3-101': { title: 'Tidewrack Lamps', pages: 1 },
  'ao3-102': { title: 'Salt on the Stairs', pages: 1, check: 24 },
  'ao3-103': { title: 'Ferry Bell', pages: 1 },
  'ao3-104': { title: 'Quarry Signal', pages: 1, empty: true },
  'ffnet-201': { title: 'A Door in the Lamp Room', pages: 3 },
  'ffnet-202': { title: 'Ledger Moths', pages: 1, missing: true },
  'ffnet-203': { title: 'The Long Table', pages: 28 },
};

// The fake site's address for one page. AO3 has one page; FF.net has one page per chapter.
function pageUrl(key: string, n: number): string {
  const [site, id] = key.split('-');
  return site === 'ao3'
    ? `https://archiveofourown.org/works/${id}?view_full_work=true&view_adult=true`
    : `https://www.fanfiction.net/s/${id}/${n}/`;
}

// The site window in the browser: reads answer from the fixtures, a human check clears after its reads, and nothing
// is asked of a real site.
function mockSite(state: { url: string | null; reads: number }): SiteWindow {
  return {
    async open(url) {
      state.url = url;
      state.reads = 0;
    },
    async read(): Promise<SiteRead> {
      if (!state.url) throw new Error('The site window is closed.');
      state.reads += 1;
      const link = findLinks(state.url)[0];
      const fixture = link ? FETCH_FIXTURES[link.key] : undefined;
      // A library fic's own page (a check) always reads as a fic in the mock; a link that is not a fic is missing.
      if (!link) return { kind: 'missing', url: state.url, html: null };
      if (!fixture) return { kind: 'fic', url: state.url, html: '<div class="mock-page">Invented text.</div>' };
      if (fixture.missing) return { kind: 'missing', url: state.url, html: null };
      if (fixture.check && state.reads <= fixture.check) return { kind: 'check', url: state.url, html: null };
      if (state.reads === 1) return { kind: 'loading', url: state.url, html: null };
      return { kind: 'fic', url: state.url, html: `<div class="mock-page" data-key="${link.key}">${fixture.empty ? '' : 'Invented text.'}</div>` };
    },
    async readList(): Promise<OwnListRead> {
      if (!state.url) throw new Error('The site window is closed.');
      state.reads += 1;
      const url = state.url;
      const base = { url, html: null, account: null };
      if (url.endsWith('/users/login')) return state.reads < 14 ? { ...base, kind: 'sign_in' } : { ...base, url: 'https://archiveofourown.org/users/quay_reader', kind: 'signed_in', account: 'quay_reader' };
      return { ...base, kind: 'list', html: '<p>Invented.</p>', account: url.includes('/users/') ? 'quay_reader' : null };
    },
    async show() {},
    async close() {
      state.url = null;
    },
    async onCancelled() {
      return () => {};
    },
  };
}

