// Wire types, serde snake_case. Mirrors spec-app-contract.md; keep in step with the Rust side.
export type ReadingStatus = 'to_read' | 'reading' | 'read';
export type FicStatus = 'finished' | 'ongoing' | 'abandoned' | 'unknown';
export type Site = 'ao3' | 'ffnet' | 'other';
export interface FandomRef {
  id: number;
  name: string;
  colour: string; // "#rrggbb"
}
// A fic's place in a series. number: AO3's own; null for a series the person named.
export interface SeriesPart {
  number: string | null;
  name: string;
  part: number;
}
export interface FicSummary {
  id: number;
  title: string;
  author: string;
  fandoms: FandomRef[];
  pairing: string | null; // several have ", " between them, see lib/pairings.ts
  words: number;
  chapters: number;
  reading_status: ReadingStatus;
  fic_status: FicStatus;
  site: Site;
  review_count: number;
  added_at: string;
  cover: string; // absolute path of the small png, or a data URL in the mock
  removed: boolean;
  // 0 to 1 by words read; null when the fic was never opened in the reader.
  progress: number | null;
  last_read_at: string | null;
  // Chapters added by themselves since the person last opened the reader; 0 otherwise.
  new_chapters: number;
  // Not on the site any more at the last check.
  gone: boolean;
  // Typos (spec-typos.md): unsure ones not answered yet, and sure ones applied but not answered.
  typos_unsure: number;
  typos_new: number;
  // The person's own shelves it stands on, by name.
  shelves: string[];
  series: SeriesPart[];
}
export interface ChapterRow {
  index: number;
  title: string;
  words: number;
  cuts: number;
  reviews: number;
}
export interface FicDetail extends FicSummary {
  summary: string | null;
  // Made from a PDF because the story is no longer on the site.
  from_pdf?: boolean;
  source_url: string | null;
  rating: string | null;
  language: string | null;
  characters: string[];
  tags: string[];
  published: string | null;
  updated: string | null;
  chapter_list: ChapterRow[];
  cut_count: number;
  translation_count: number;
  problems: string[];
}
export type Decision = 'cut' | 'keep';
export interface PassageItem {
  id: string;
  fic_id: number;
  fic_title: string;
  chapter: string;
  position: 'start' | 'end' | 'whole chapter' | 'other';
  text: string;
  kind: string;
  why: string[];
  guess: Decision | null;
  state: 'review' | 'cut' | 'kept';
  answered: boolean;
  before: string | null;
  after: string | null;
}
export interface FicPatch {
  title?: string;
  author?: string;
  fandoms?: string[];
  pairing?: string | null;
  reading_status?: ReadingStatus;
  fic_status?: FicStatus;
  summary?: string | null;
  // A link says its site itself. With no link, only the site is known.
  source?: { site: Site; url: string | null };
  series?: SeriesPart[];
}
export interface FandomRow extends FandomRef {
  fics: number;
  merged: string[]; // the names shown under this one
}
export type ImportOutcome =
  | { kind: 'added'; fic_id: number; title: string; cut: number; review: number }
  | { kind: 'already_here'; fic_id: number; title: string }
  | { kind: 'newer_copy'; fic_id: number; title: string; token: string; old_chapters: number; new_chapters: number }
  | { kind: 'pdf_queued'; file: string; title: string; site: Site } // link found, waiting for a fresh copy
  | { kind: 'pdf_here'; file: string; fic_id: number; title: string } // that fic is already in the library
  | { kind: 'pdf_no_link'; file: string; token: string; title: string } // kept; the person can paste its link or use the PDF
  | { kind: 'failed'; name: string; reason: string };
export interface ImportProgress {
  job: number;
  done: number;
  total: number;
  current: string | null;
  finished: boolean;
  results: ImportOutcome[];
}
export interface ItemRef {
  fic_id: number;
  id: string;
}

// Links (spec-links.md). A fic link found in pasted text, in order, without duplicates.
export interface LinkView {
  key: string;
  site: 'ao3' | 'ffnet';
  url: string;
  known: { fic_id: number; title: string; removed: boolean } | null;
}
// One step of a fetch: the page side loads next_url after wait_ms, or the EPUB is built (finished holds its path).
export interface FetchStep {
  key: string;
  site: 'ao3' | 'ffnet';
  title: string | null;
  done: number;
  total: number | null;
  next_url: string | null;
  wait_ms: number;
  finished: string | null;
}
export type SiteKind = 'fic' | 'list' | 'check' | 'login' | 'blocked' | 'missing' | 'loading' | 'other';
// A story's summary, or the author's page that has it.
export interface SummaryFound {
  summary: string | null;
  author_url: string | null;
}

// A person's own list on a site, page by page: AO3 bookmarks, FF.net favourites.
export interface ListedFic {
  key: string;
  url: string;
  title: string;
  author: string;
  fandoms: string[];
  pairing: string | null;
  words: number | null;
  known: LinkView['known'];
}
export interface ListView {
  name?: string | null; // of a series
  items: ListedFic[];
  next: string | null;
  total: number | null;
  // Entries that are not a fic the app can get: a series, a deleted work.
  others: number;
}
// account: the AO3 name of the person who is signed in.
export interface OwnListRead {
  // empty: the page of the favourites with none on it, which is also what someone who is not signed in gets.
  kind: 'list' | 'empty' | 'sign_in' | 'signed_in' | 'check' | 'blocked' | 'loading' | 'gone';
  url: string;
  html: string | null;
  account: string | null;
}

// What the site window's reader script reports. html is set for a fic, and for an author's page (list).
export interface SiteRead {
  kind: SiteKind;
  url: string;
  html: string | null;
}

// Sync between the PC and the phone on the same Wi-Fi (spec-sync.md). Field names follow the backend contract.
export type SyncRole = 'pc' | 'phone';

export interface SyncActivity {
  kind: 'idle' | 'looking' | 'connecting' | 'syncing' | 'error';
  done: number;
  total: number;
  message: string | null;
}

export interface SyncResult {
  fics_in: number;
  fics_out: number;
  changes_in: number;
  changes_out: number;
}

export interface SyncPeer {
  id: string;
  name: string;
  last_sync: string | null;
  last_result: SyncResult | null;
  reachable: boolean | null;
}

export interface RemovalAsk {
  fic_id: number;
  title: string;
  author: string;
  from_name: string;
  removed_at: string | null;
}

export interface SyncPairing {
  code: string;
  expires_in: number;
  addresses: string[];
}

export interface SyncState {
  role: SyncRole;
  device_name: string;
  peers: SyncPeer[];
  activity: SyncActivity;
  asks: RemovalAsk[];
  // PC only.
  pairing: SyncPairing | null;
  listening: boolean;
  start_with_windows: boolean;
}

export interface FoundPc {
  name: string;
  address: string;
  id: string;
}

// The reader (spec-reader.md). A spot is a place in the text that survives edits to the chapters.
export interface Spot {
  chapter: number; // 0-based index in chapters
  block: number; // data-b of the leaf block inside the chapter
  char: number; // code points into the block's text
  text: string; // the first 48 code points of the block's text, whitespace collapsed
}
export interface ReaderChapter {
  title: string;
  words: number;
}
export interface Bookmark {
  id: string;
  spot: Spot;
  note: string | null;
  created_at: string;
}
export interface ReaderBook {
  fic_id: number;
  title: string;
  author: string;
  cover_url_path: string | null;
  chapters: ReaderChapter[];
  words: number;
  spot: Spot | null;
  spot_at: number; // ms; 0 when none
  spot_device: string | null; // the other device's name when the newest spot came from sync
  bookmarks: Bookmark[];
  reading_status: ReadingStatus;
}
export interface SearchHit {
  chapter: number;
  block: number;
  char: number;
  len: number;
  before: string;
  hit: string;
  after: string;
}
export interface SearchResult {
  hits: SearchHit[];
  more: boolean;
}
// Typos (spec-typos.md). A fix is a change the app made or wants to make to the clean copy; "mine" is an edit the
// person made in the reader. For "mine", key is the edit's id.
// 'mine' is an edit by hand. 'canadian' stands for all of a fic's words put into Canadian spelling (`places` of them).
export type FixKind = 'doubled' | 'misspelt' | 'stuck' | 'spacing' | 'spelling' | 'mine' | 'canadian';
export type FixState = 'fixed' | 'undone' | 'unsure';
export interface FixItem {
  key: string;
  fic_id: number;
  fic_title: string;
  chapter: string;
  kind: FixKind;
  state: FixState;
  sure: boolean;
  answered: boolean;
  old: string;
  new: string;
  before: string;
  after: string;
  places: number;
}
export interface FixRef {
  fic_id: number;
  key: string;
}
// A place in the reader's text, as the reader holds it (the same fields as a spot, without its text).
export interface SpotPlace {
  chapter: number;
  block: number;
  char: number;
}
// A text selected in the reader, within one chapter.
export interface TextSpan extends SpotPlace {
  end_block: number;
  end_char: number;
}
export interface SentenceAt {
  sentence: string;
  word: string;
  word_start: number; // code points into sentence
}
export interface EditOffer {
  old: string;
  new: string;
  places: number;
}
export interface EditSaved {
  changed: boolean;
  offer: EditOffer | null;
}

// A font the person added. path is what assetUrl() turns into a URL.
export interface FontRow {
  id: string;
  name: string;
  path: string;
}
export interface FontsAdded {
  added: FontRow[];
  problems: string[];
}

// Keeping fics current: the checks that run in the background.
export type CheckSite = 'ao3' | 'ffnet';
export interface DueCheck {
  fic_id: number;
  site: CheckSite;
  url: string;
  title: string;
}
export type CheckResult = 'same' | 'filled' | 'added' | 'asks' | 'cannot';
export interface CheckStep {
  next_url: string | null;
  wait_ms: number;
  done: null | { result: CheckResult; added: number };
}
export type CheckReason = 'missing' | 'blocked' | 'check' | 'login' | 'timeout';

// The lasting list of fics to get from the sites, and the PDFs waiting for a link.
export type WantedState = 'waiting' | 'failed' | 'gone' | 'no_link';
export interface Wanted {
  key: string; // 'ffnet-123', or 'pdf-<token>' while it has no link
  url: string | null;
  site: Site | null;
  title: string;
  from: 'pdf' | 'link';
  state: WantedState;
  reason: string | null;
  has_pdf: boolean;
}
export interface KoboView {
  connected: boolean;
  name: string | null;
  running: boolean;
  done: number;
  total: number;
  last: { at: string; written: number; removed: number; failed: number } | null;
  problem: string | null;
}

// What a search of every fic found in one of them: how many places, and the first few with their chapters' titles.
export interface FoundIn {
  fic_id: number;
  count: number;
  hits: SearchHit[];
  titles: string[];
}
// run: the number of the search it belongs to. done: how many fics it went through so far.
export interface SearchFound {
  run: number;
  done: number;
  found: FoundIn | null;
}

// Backups, PC only. last_at is in seconds.
export interface BackupView {
  folder: string | null;
  last_at: number | null;
  last_bytes: number | null;
  running: boolean;
  problem: string | null;
}
export interface BackupInfo {
  path: string;
  bytes: number;
  fics: number;
  missing: number;
}

// Reading aloud, on the phone. The words of the fic are in a file, and voice is the folder of the voice, once it is there.
export interface ListenReady {
  path: string;
  voice: string | null;
  url: string;
  bytes: number;
}
export interface ListenNow {
  state: 'loading' | 'playing' | 'paused' | 'stopped' | 'ended' | 'failed';
  // What sounds now. None before the first words.
  fic?: number;
  title?: string;
  chapter?: number;
  block?: number;
  char?: number;
  len?: number;
  problem?: string | null;
}
// Where the voice was last, also with the app closed. at: milliseconds.
export interface ListenPlace {
  fic: number;
  chapter: number;
  block: number;
  char: number;
  atEnd: boolean;
  at: number;
}
export type VoiceStep = { done: number; total: number } | { ok: true } | { failed: true };
export type ListenAct = 'play' | 'pause' | 'stop' | 'back' | 'on';
