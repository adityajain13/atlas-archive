// The reader for the browser and tests: invented chapters with the shapes the real cleaner gives (paragraphs, dialogue,
// scene breaks, a blockquote, a list, centred text, a tiny image, a table), spots and bookmarks in memory, and a
// search that folds quotes and accents the way the desktop does. Nothing here is text from a real fic.
import type {
  Bookmark,
  FicDetail,
  FicSummary,
  FontRow,
  FontsAdded,
  ReaderBook,
  ReadingStatus,
  SearchHit,
  SearchResult,
  Spot,
} from './types';
import type { Backend } from './backend';

type Api = Pick<
  Backend,
  | 'readerOpen'
  | 'readerChapter'
  | 'readerSaveSpot'
  | 'readerSearch'
  | 'bookmarkAdd'
  | 'bookmarkUpdate'
  | 'bookmarkRemove'
  | 'fontsList'
  | 'fontsAdd'
  | 'fontsRemove'
  | 'openUrl'
  | 'pickFonts'
>;

interface Env {
  find(id: number): { summary: FicSummary; detail: FicDetail };
  changed(): void;
}

const SEARCH_LIMIT = 300;
const SPOT_TEXT = 48;

const FIRST = ['Mara', 'Quay', 'Ila', 'Brandt', 'Ines', 'Petra', 'Sol', 'Wren', 'Tobias', 'Marlow'];
const THINGS = ['lantern', 'ledger', 'harbour wall', 'bell', 'tide table', 'rope', 'kettle', 'map case', 'stair rail', 'lamp'];
const VERBS = ['counted', 'carried', 'hid', 'mended', 'lost', 'found', 'wrote out', 'turned over', 'folded'];
const PLACES = ['the quay', 'the lamp room', 'the long table', 'the upper stair', 'the boathouse', 'the market hall'];
const ADJ = ['wet', 'narrow', 'old', 'grey', 'patient', 'uneven', 'bright', 'cold'];
const SAID = ['said', 'answered', 'asked', 'added'];
const LONG_WORD = 'Quartermasterrestrictionsnonsenseunderwriting';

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

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

// A leaf block as the cleaner leaves it: a tag, its attributes and inner HTML, and the plain text a search sees.
interface Leaf {
  tag: string;
  attrs: string;
  inner: string;
  text: string;
}

// A run of leaves that sit in one container (a list, or the cells of a table).
interface Piece {
  wrap: 'ul' | 'table' | null;
  leaves: Leaf[];
}

// The chapter's pieces in document order. The numbers are given once the list is laid out.
function chapterPieces(fic: number, chapter: number): Piece[] {
  const r = rng(fic * 7919 + chapter * 104729 + 17);
  const pick = <T,>(xs: T[]) => xs[Math.floor(r() * xs.length)];
  const sentence = () => {
    const who = pick(FIRST);
    const forms = [
      `${who} ${pick(VERBS)} the ${pick(ADJ)} ${pick(THINGS)} near ${pick(PLACES)}.`,
      `Nobody on ${pick(PLACES)} had asked for the ${pick(THINGS)}, and ${who} ${pick(VERBS)} it anyway.`,
      `The ${pick(ADJ)} ${pick(THINGS)} was still warm when ${who} ${pick(VERBS)} it.`,
      `By the time the lamps were lit, ${who} had ${pick(VERBS)} every ${pick(THINGS)} on ${pick(PLACES)}.`,
    ];
    return pick(forms);
  };
  const paragraph = (n: number) => Array.from({ length: n }, sentence).join(' ');
  const leaf = (tag: string, text: string, inner = esc(text), attrs = ''): Leaf => ({ tag, attrs, inner, text });
  const pieces: Piece[] = [];
  const solo = (l: Leaf) => pieces.push({ wrap: null, leaves: [l] });

  if (chapter % 4 === 0) solo(leaf('h2', 'Part one of the story'));
  const count = 36 + Math.floor(r() * 30);
  for (let i = 0; i < count; i += 1) {
    const roll = r();
    if (roll < 0.46) {
      solo(leaf('p', paragraph(3 + Math.floor(r() * 4))));
    } else if (roll < 0.6) {
      solo(leaf('p', sentence()));
    } else if (roll < 0.72) {
      const [open, close] = r() < 0.5 ? ['\u201c', '\u201d'] : ['"', '"'];
      const speech = sentence().replace(/\.$/, '');
      solo(leaf('p', `${open}${speech},${close} ${pick(FIRST)} ${pick(SAID)}. ${sentence()}`));
    } else if (roll < 0.76) {
      solo(r() < 0.5 ? { tag: 'hr', attrs: '', inner: '', text: '' } : leaf('p', '***'));
    } else if (roll < 0.8) {
      solo(leaf('blockquote', paragraph(2)));
    } else if (roll < 0.83) {
      pieces.push({ wrap: 'ul', leaves: [sentence(), sentence(), sentence()].map((t) => leaf('li', t)) });
    } else if (roll < 0.86) {
      solo(leaf('p', `The end of part ${1 + (chapter % 3)}`, undefined, ' class="center"'));
    } else if (roll < 0.875 && chapter % 3 === 0) {
      solo({
        tag: 'p',
        attrs: '',
        inner: '<img src="data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7" alt="A small drawing of a lamp">',
        text: '',
      });
    } else if (roll < 0.9) {
      solo(leaf('p', `${sentence()} The ${LONG_WORD} wrote on the margin.`));
    } else {
      const first = sentence();
      const notes = 'The notes are kept at the invented archive for anyone who asks.';
      solo({
        tag: 'p',
        attrs: '',
        inner: `${esc(first)} The notes are kept at <a href="https://example.com/invented-notes">the invented archive</a> for anyone who asks.`,
        text: `${first} ${notes}`,
      });
    }
    if (chapter % 6 === 2 && i === Math.floor(count / 2)) {
      const cells = ['Harbour ledger', 'Quay Ledger', 'Lamp room count', 'Bell roster', 'Tide notes', 'Map case key'];
      pieces.push({ wrap: 'table', leaves: cells.map((x) => leaf('td', x)) });
    }
  }
  return pieces;
}

// Numbers the leaves in document order and wraps lists and tables. Returns the chapter HTML and each block's text.
function numbered(pieces: Piece[]): { html: string; texts: string[] } {
  const texts: string[] = [];
  const render = (l: Leaf) => {
    const b = texts.length;
    texts.push(l.text);
    if (l.tag === 'hr') return `<hr data-b="${b}">`;
    return `<${l.tag} data-b="${b}"${l.attrs}>${l.inner}</${l.tag}>`;
  };
  const out = pieces.map((piece) => {
    if (piece.wrap === 'ul') return `<ul>${piece.leaves.map(render).join('')}</ul>`;
    if (piece.wrap === 'table') {
      const cells = piece.leaves.map(render);
      const rows: string[] = [];
      for (let i = 0; i < cells.length; i += 3) rows.push(`<tr>${cells.slice(i, i + 3).join('')}</tr>`);
      return `<table>${rows.join('')}</table>`;
    }
    return render(piece.leaves[0]);
  });
  return { html: out.join('\n'), texts };
}

// Context around a hit ends on whole words: a word cut in half is dropped from the edge it was cut at.
function wordsBefore(text: string): string {
  const at = text.search(/\s\S*$/);
  return at >= 0 ? text.slice(at) : text;
}
function wordsAfter(text: string): string {
  const at = text.search(/\S*\s*$/);
  return at > 0 ? text.slice(0, at) : text;
}

// Spot text as the desktop keeps it: whitespace collapsed, first 48 code points.
export function spotTextOfString(text: string): string {
  return Array.from(text.replace(/\s+/g, ' ').replace(/^\s+/, '')).slice(0, SPOT_TEXT).join('');
}

// Folds a code point for search: lower case, curly quotes as straight, accents dropped. One code point in, one out.
function fold(ch: string): string {
  const map: Record<string, string> = { '\u2018': "'", '\u2019': "'", '\u201c': '"', '\u201d': '"' };
  if (map[ch]) return map[ch];
  const base = ch.normalize('NFD')[0] ?? ch;
  return base.toLowerCase();
}

function foldAll(s: string): string[] {
  return Array.from(s, fold);
}

export function createMockReader(env: Env): Api {
  // Chapters are built on first use and kept, so a search and a reading see the same text.
  const cache = new Map<number, { html: string; texts: string[] }[]>();
  const chapters = (id: number) => {
    let built = cache.get(id);
    if (!built) {
      const { detail } = env.find(id);
      built = detail.chapter_list.map((_, c) => numbered(chapterPieces(id, c)));
      cache.set(id, built);
    }
    return built;
  };

  const spots = new Map<number, { spot: Spot; at: number; progressAt: number }>();
  const bookmarks = new Map<number, Bookmark[]>();
  let nextBookmark = 1;
  let fonts: FontRow[] = [];
  let nextFont = 1;

  const initialSpot = (id: number): Spot | null => {
    const { summary, detail } = env.find(id);
    if (summary.progress === null) return null;
    const chapter = Math.min(detail.chapter_list.length - 1, Math.floor(summary.progress * detail.chapter_list.length));
    const texts = chapters(id)[chapter].texts;
    const block = Math.min(texts.length - 1, 3);
    return { chapter, block, char: 0, text: spotTextOfString(texts[block]) };
  };

  const progressFor = (id: number, spot: Spot): number => {
    const { detail } = env.find(id);
    const n = detail.chapter_list.length;
    const blocks = chapters(id)[spot.chapter].texts.length || 1;
    return Math.min(1, (spot.chapter + spot.block / blocks) / n);
  };

  const bookFor = (id: number): ReaderBook => {
    const { summary, detail } = env.find(id);
    const saved = spots.get(id);
    const spot = saved?.spot ?? initialSpot(id);
    const list = bookmarks.get(id) ?? [];
    return {
      fic_id: id,
      title: summary.title,
      author: summary.author,
      cover_url_path: null,
      chapters: detail.chapter_list.map((c) => ({ title: `Chapter ${c.index}: ${c.title}`, words: c.words })),
      words: detail.chapter_list.reduce((sum, c) => sum + c.words, 0),
      spot,
      spot_at: saved?.at ?? 0,
      spot_device: null,
      bookmarks: list.map((b) => ({ ...b, spot: { ...b.spot } })),
      reading_status: summary.reading_status,
    };
  };

  const setStatus = (id: number, status: ReadingStatus) => {
    const { summary, detail } = env.find(id);
    summary.reading_status = detail.reading_status = status;
  };

  return {
    async readerOpen(id) {
      const { summary } = env.find(id);
      if (summary.removed) throw new Error('That fic is not in the library any more.');
      if (summary.reading_status === 'to_read') {
        setStatus(id, 'reading');
        env.changed();
      }
      return bookFor(id);
    },

    async readerChapter(id, chapter) {
      const part = chapters(id)[chapter];
      if (!part) throw new Error('That chapter is not in this fic.');
      return part.html;
    },

    async readerSaveSpot(id, spot, atEnd) {
      const { summary, detail } = env.find(id);
      const at = Date.now();
      spots.set(id, { spot: { ...spot }, at, progressAt: at });
      const progress = atEnd ? 1 : progressFor(id, spot);
      summary.progress = detail.progress = progress;
      summary.last_read_at = detail.last_read_at = new Date(at).toISOString();
      if (atEnd && summary.reading_status !== 'read') {
        setStatus(id, 'read');
        env.changed();
      }
    },

    async readerSearch(id, query): Promise<SearchResult> {
      const q = foldAll(query.trim());
      if (q.length === 0) return { hits: [], more: false };
      const hits: SearchHit[] = [];
      let more = false;
      const parts = chapters(id);
      outer: for (let c = 0; c < parts.length; c += 1) {
        const texts = parts[c].texts;
        for (let b = 0; b < texts.length; b += 1) {
          const raw = Array.from(texts[b]);
          const folded = foldAll(texts[b]);
          for (let i = 0; i + q.length <= folded.length; i += 1) {
            let same = true;
            for (let k = 0; k < q.length; k += 1) {
              if (folded[i + k] !== q[k]) {
                same = false;
                break;
              }
            }
            if (!same) continue;
            if (hits.length === SEARCH_LIMIT) {
              more = true;
              break outer;
            }
            hits.push({
              chapter: c,
              block: b,
              char: i,
              len: q.length,
              before: wordsBefore(raw.slice(Math.max(0, i - 30), i).join('')),
              hit: raw.slice(i, i + q.length).join(''),
              after: wordsAfter(raw.slice(i + q.length, i + q.length + 30).join('')),
            });
          }
        }
      }
      return { hits, more };
    },

    async bookmarkAdd(id, spot, note) {
      const list = bookmarks.get(id) ?? [];
      const mark: Bookmark = { id: `bm${nextBookmark++}`, spot: { ...spot }, note, created_at: new Date().toISOString() };
      bookmarks.set(id, [...list, mark]);
      return mark;
    },

    async bookmarkUpdate(id, bookmarkId, note) {
      const list = bookmarks.get(id) ?? [];
      const mark = list.find((b) => b.id === bookmarkId);
      if (!mark) throw new Error('That bookmark is gone.');
      mark.note = note;
    },

    async bookmarkRemove(id, bookmarkId) {
      bookmarks.set(
        id,
        (bookmarks.get(id) ?? []).filter((b) => b.id !== bookmarkId),
      );
    },

    async fontsList() {
      return fonts.map((f) => ({ ...f }));
    },

    async fontsAdd(paths): Promise<FontsAdded> {
      const added: FontRow[] = [];
      const problems: string[] = [];
      for (const path of paths) {
        const name = path.split(/[\\/]/).pop() ?? path;
        if (!/\.(ttf|otf|woff2?)$/i.test(name)) {
          problems.push(`${name} is not a font file.`);
          continue;
        }
        const row: FontRow = { id: `f${nextFont++}`, name: name.replace(/\.[^.]+$/, ''), path };
        fonts = [...fonts, row];
        added.push({ ...row });
      }
      return { added, problems };
    },

    async fontsRemove(id) {
      fonts = fonts.filter((f) => f.id !== id);
    },

    async openUrl(url) {
      if (!/^https?:\/\//i.test(url)) throw new Error('Only web addresses can be opened.');
      window.open(url, '_blank', 'noopener');
    },

    async pickFonts() {
      return ['Sample Serif.otf'];
    },
  };
}
