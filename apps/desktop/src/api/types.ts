// Wire types, serde snake_case. Mirrors spec-app-contract.md; keep in step with the Rust side.
export type ReadingStatus = 'to_read' | 'reading' | 'read';
export type FicStatus = 'finished' | 'ongoing' | 'abandoned' | 'unknown';
export type Site = 'ao3' | 'ffnet' | 'other';
export interface FandomRef {
  id: number;
  name: string;
  colour: string; // "#rrggbb"
}
export interface FicSummary {
  id: number;
  title: string;
  author: string;
  fandoms: FandomRef[];
  pairing: string | null;
  words: number;
  chapters: number;
  reading_status: ReadingStatus;
  fic_status: FicStatus;
  site: Site;
  review_count: number;
  added_at: string;
  cover: string; // absolute path of the small png, or a data URL in the mock
  removed: boolean;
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
}
export interface FandomRow extends FandomRef {
  fics: number;
}
export type ImportOutcome =
  | { kind: 'added'; fic_id: number; title: string; cut: number; review: number }
  | { kind: 'already_here'; fic_id: number; title: string }
  | { kind: 'newer_copy'; fic_id: number; title: string; token: string; old_chapters: number; new_chapters: number }
  | { kind: 'pdf'; name: string }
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
export interface LibraryInfo {
  folder: string;
  fics: number;
  version: string;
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
