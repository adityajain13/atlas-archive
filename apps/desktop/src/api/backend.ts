import type {
  Decision,
  FetchStep,
  LinkView,
  SiteRead,
  FandomRow,
  FicDetail,
  FicPatch,
  FicSummary,
  ImportProgress,
  ItemRef,
  LibraryInfo,
  PassageItem,
  ReadingStatus,
  FoundPc,
  SyncPeer,
  SyncState,
  SummaryFound,
} from './types';

export type DropEvent = { kind: 'enter' } | { kind: 'leave' } | { kind: 'drop'; paths: string[] };

// The commands the UI uses. The Tauri backend and the in-browser mock both implement this.
// Argument keys are camelCase on the JS side (Tauri maps them to the Rust parameter names); item objects keep the
// contract's snake_case fields.
export interface Backend {
  listFics(): Promise<FicSummary[]>;
  getFic(id: number): Promise<FicDetail>;
  updateFic(id: number, patch: FicPatch): Promise<FicDetail>;
  setReadingStatus(ids: number[], status: ReadingStatus): Promise<void>;
  removeFic(id: number): Promise<void>;
  putBackFic(id: number): Promise<void>;
  listReview(ficId?: number): Promise<PassageItem[]>;
  listCuts(ficId: number): Promise<PassageItem[]>;
  answer(items: ItemRef[], decision: Decision): Promise<void>;
  acceptGuesses(items: ItemRef[]): Promise<void>;
  undoLastAnswer(): Promise<boolean>;
  listFandoms(): Promise<FandomRow[]>;
  setFandomColour(id: number, colour: string): Promise<void>;
  renameFandom(id: number, name: string): Promise<FandomRow[]>;
  importPaths(paths: string[]): Promise<number>;
  cancelImport(job: number): Promise<void>;
  useNewerCopy(token: string): Promise<void>;
  discardNewerCopy(token: string): Promise<void>;
  // Writes a clean copy. Resolves false when the person cancels the save. The desktop asks for a path; the phone
  // shows its own save screen.
  saveCopy(id: number, suggestedName: string): Promise<boolean>;
  openFic(id: number): Promise<void>;
  // Phone only: the share sheet. The desktop never shows the Share button, so this is never called there.
  shareFic(id: number): Promise<void>;
  openSource(id: number): Promise<void>;
  libraryInfo(): Promise<LibraryInfo>;
  onImportProgress(cb: (p: ImportProgress) => void): Promise<() => void>;
  onLibraryChanged(cb: () => void): Promise<() => void>;
  // Dialogs and drops. In the browser these come from the mock.
  pickFiles(): Promise<string[] | null>;
  pickFolder(): Promise<string[] | null>;
  onFileDrop(cb: (event: DropEvent) => void): Promise<() => void>;
  assetUrl(path: string): string;
  // Links and fetching (spec-links.md). The desktop and the phone run the same steps; the site window is the page
  // that loads each fic.
  parseLinks(text: string): Promise<LinkView[]>;
  fetchBegin(url: string): Promise<FetchStep>;
  fetchPage(key: string, pageUrl: string, html: string): Promise<FetchStep>;
  fetchDrop(key: string): Promise<void>;
  // Reads an FF.net page for the summary of one story.
  readSummary(html: string, number: string): Promise<SummaryFound>;
  site: SiteWindow;
  // Calls cb with text the phone was shared (and at start). Never called on the desktop.
  onLinksShared(cb: (text: string) => void): Promise<() => void>;
  // Sync (spec-sync.md). The PC listens; the phone connects. Errors are plain sentences to show the person.
  syncState(): Promise<SyncState>;
  // Phone: connect and sync now. On the PC this does nothing (the phone starts it).
  syncNow(): Promise<void>;
  syncForget(peerId: string): Promise<void>;
  syncAnswerRemoval(ficId: number, remove: boolean): Promise<void>;
  syncSetDeviceName(name: string): Promise<void>;
  // PC.
  syncStartPairing(): Promise<void>;
  syncStopPairing(): Promise<void>;
  syncSetStartWithWindows(on: boolean): Promise<void>;
  // Phone.
  syncFind(): Promise<FoundPc[]>;
  syncPair(address: string, code: string): Promise<SyncPeer>;
  // Fires whenever the sync state changes. It carries no payload: read syncState() again.
  onSyncChanged(cb: () => void): Promise<() => void>;
}

export interface SiteWindow {
  open(url: string, title: string): Promise<void>;
  read(): Promise<SiteRead>;
  show(show: boolean): Promise<void>;
  close(): Promise<void>;
  // Calls cb when the person closes the site window (or presses Cancel on the phone) while it is in front.
  onCancelled(cb: () => void): Promise<() => void>;
}
