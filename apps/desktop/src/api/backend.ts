import type {
  Bookmark,
  Decision,
  FontRow,
  FontsAdded,
  ReaderBook,
  SearchResult,
  Spot,
  FetchStep,
  ListView,
  OwnListRead,
  LinkView,
  SiteRead,
  FandomRow,
  FicDetail,
  FicPatch,
  FicSummary,
  ImportProgress,
  ItemRef,
  PassageItem,
  ReadingStatus,
  FoundPc,
  SyncPeer,
  SyncState,
  SummaryFound,
  DueCheck,
  CheckStep,
  CheckReason,
  Wanted,
  KoboView,
  FixItem,
  FixRef,
  SentenceAt,
  SpotPlace,
  TextSpan,
  EditSaved,
  SearchFound,
  ListenAct,
  ListenNow,
  ListenPlace,
  ListenReady,
  VoiceStep,
  BackupView,
  BackupInfo,
} from './types';

export type DropEvent = { kind: 'enter' } | { kind: 'leave' } | { kind: 'drop'; paths: string[] };

export interface HomeWifi {
  name: string | null; // null: any Wi-Fi
  allowed: boolean; // the closed app may see the name of the Wi-Fi
  location: boolean; // the phone's location switch, which hides the name when it is off
}

export type HomeWifiPick = 'saved' | 'denied' | 'location_off' | 'no_wifi';

export interface Recheck {
  done: number;
  total: number;
}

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
  // Deletes a removed fic for good, with its files, answers and reading spot.
  deleteFic(id: number): Promise<void>;
  // The person's own shelves. A shelf is there as long as a fic stands on it.
  shelve(ids: number[], shelf: string, on: boolean): Promise<void>;
  // null takes the shelf away; its fics stay in the library.
  renameShelf(from: string, to: string | null): Promise<void>;
  // Looks through every fic and resolves when it is done. What it finds comes through onSearchFound. A search with a
  // new number ends the one before it.
  searchAll(query: string, run: number): Promise<void>;
  onSearchFound(cb: (f: SearchFound) => void): Promise<() => void>;
  // Reading aloud; null where the app cannot. The voice is downloaded once: voiceGet, then voiceUnpack gives its folder.
  listenShell(): Promise<ListenShell | null>;
  // Backups, PC only.
  backupState(): Promise<BackupView>;
  backupNow(): Promise<void>;
  // False when the person cancels.
  backupPickFolder(): Promise<boolean>;
  backupOff(): Promise<void>;
  onBackupChanged(cb: () => void): Promise<() => void>;
  // Picks a backup and checks it. It takes the library's place at restoreStart, which starts the app again.
  restorePick(): Promise<BackupInfo | null>;
  restoreStart(): Promise<void>;
  restoreDrop(): Promise<void>;
  listReview(ficId?: number): Promise<PassageItem[]>;
  // Typos (spec-typos.md). Sure fixes are applied at once; unsure ones wait for an answer. apply: true puts the fix in
  // the clean copy, false leaves the author's text.
  fixesList(ficId?: number): Promise<FixItem[]>;
  fixesAnswer(items: FixRef[], apply: boolean): Promise<void>;
  // The sentence around a held word in the reader, and the change the person saves for it. The original file is never
  // changed.
  editSentenceAt(ficId: number, spot: SpotPlace): Promise<SentenceAt>;
  editSave(ficId: number, spot: SpotPlace, sentenceOld: string, sentenceNew: string): Promise<EditSaved>;
  // Changes a word or a few words in the whole book. Resolves with the number of places changed.
  editEverywhere(ficId: number, old: string, next: string): Promise<number>;
  // Deletes a selected text. Resolves with the id of the edit, for editRemove to bring it back.
  editCut(ficId: number, span: TextSpan): Promise<string>;
  editRemove(ficId: number, id: string): Promise<void>;
  // Own words in place of a fix: `line` is what the clean copy says there now. Gives the id of the edit it became.
  fixEdit(ficId: number, key: string, line: string, text: string): Promise<string>;
  // Whether American spelling is shown as Canadian. A change reaches the fics in the background.
  spelling(): Promise<boolean>;
  spellingSet(canadian: boolean): Promise<void>;
  listCuts(ficId: number): Promise<PassageItem[]>;
  answer(items: ItemRef[], decision: Decision): Promise<void>;
  // Several answers at once, each undone on its own.
  answerEach(picks: (ItemRef & { decision: Decision })[]): Promise<void>;
  acceptGuesses(items: ItemRef[]): Promise<void>;
  undoLastAnswer(): Promise<boolean>;
  listFandoms(): Promise<FandomRow[]>;
  setFandomColour(id: number, colour: string): Promise<void>;
  renameFandom(id: number, name: string): Promise<FandomRow[]>;
  mergeFandoms(ids: number[], name: string): Promise<FandomRow[]>;
  unmergeFandom(name: string): Promise<FandomRow[]>;
  importPaths(paths: string[]): Promise<number>;
  cancelImport(job: number): Promise<void>;
  useNewerCopy(token: string): Promise<void>;
  discardNewerCopy(token: string): Promise<void>;
  // Writes a clean copy. Resolves false when the person cancels the save. The desktop asks for a path; the phone
  // shows its own save screen.
  saveCopy(id: number, suggestedName: string): Promise<boolean>;
  // Writes the Review answers to a zip. Resolves false when the person cancels the save.
  exportAnswers(): Promise<boolean>;
  openFic(id: number): Promise<void>;
  // Phone only: the share sheet. The desktop never shows the Share button, so this is never called there.
  shareFic(id: number): Promise<void>;
  openSource(id: number): Promise<void>;
  onImportProgress(cb: (p: ImportProgress) => void): Promise<() => void>;
  onLibraryChanged(cb: () => void): Promise<() => void>;
  // The fics being checked again in the background, after an update or a change of spelling. `total` is 0 when it ends.
  onRecheck(cb: (p: Recheck) => void): Promise<() => void>;
  // The reader (spec-reader.md). Spots and bookmarks are saved without a library change, except when the reading
  // status changes.
  readerOpen(id: number): Promise<ReaderBook>;
  readerChapter(id: number, chapter: number): Promise<string>;
  readerSaveSpot(id: number, spot: Spot, atEnd: boolean): Promise<void>;
  readerSearch(id: number, query: string): Promise<SearchResult>;
  bookmarkAdd(id: number, spot: Spot, note: string | null): Promise<Bookmark>;
  bookmarkUpdate(id: number, bookmarkId: string, note: string | null): Promise<void>;
  bookmarkRemove(id: number, bookmarkId: string): Promise<void>;
  fontsList(): Promise<FontRow[]>;
  fontsAdd(paths: string[]): Promise<FontsAdded>;
  fontsRemove(id: string): Promise<void>;
  // Opens a web page in the person's browser. Only http and https addresses are passed on.
  openUrl(url: string): Promise<void>;
  // Picks font files. Returns the paths, or null on the desktop, where the files come back from the picker itself.
  pickFonts(): Promise<string[] | null>;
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
  // One page of the person's AO3 bookmarks or FF.net favourites.
  readList(html: string, pageUrl: string): Promise<ListView>;
  // Puts fics chosen from it on the wanted list. Resolves with how many joined it.
  wantedAdd(fics: { url: string; title: string }[], read: boolean): Promise<number>;
  // Keeping fics current (spec-current.md). The PC and the phone ask what is due; each page of a check comes back
  // with the next address to load.
  checksDue(paired: boolean): Promise<DueCheck[]>;
  checkNow(ficId: number): Promise<DueCheck>;
  checkPage(ficId: number, pageUrl: string, html: string): Promise<CheckStep>;
  checkFailed(ficId: number, reason: CheckReason): Promise<void>;
  onChecksTick(cb: () => void): Promise<() => void>;
  // The lasting list of fics to get, and the PDFs waiting for a link (spec-pdf-kobo-app.md).
  wantedList(): Promise<Wanted[]>;
  // skip: fics that already have a row. resting: sites to pass over for now.
  wantedNext(skip: string[], resting: string[]): Promise<Wanted | null>;
  wantedDone(key: string): Promise<void>;
  wantedFailed(key: string, reason: string, gone: boolean): Promise<{ usedPdf: number | null }>;
  wantedLink(key: string, url: string): Promise<Wanted>;
  // The person found a fic on the other site: the copy from this link belongs to the fic they have.
  foundElsewhere(ficId: number, url: string): Promise<void>;
  wantedUsePdf(key: string): Promise<number>;
  wantedRemove(key: string): Promise<void>;
  wantedRetry(): Promise<void>;
  onWantedChanged(cb: () => void): Promise<() => void>;
  // The Kobo, PC only.
  koboState(): Promise<KoboView>;
  koboSync(): Promise<void>;
  koboCancel(): Promise<void>;
  onKoboChanged(cb: () => void): Promise<() => void>;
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
  // Phone: whether it syncs by itself when it joins the home Wi-Fi, with the app closed. Null where that is not possible.
  homeSyncOn(): Promise<boolean | null>;
  homeSyncSet(on: boolean): Promise<void>;
  // The one Wi-Fi it keeps to. Null where a Wi-Fi cannot be picked.
  homeWifi(): Promise<HomeWifi | null>;
  homeWifiPick(): Promise<HomeWifiPick>;
  homeWifiAllow(): Promise<void>;
  homeWifiClear(): Promise<void>;
  // Fires whenever the sync state changes. It carries no payload: read syncState() again.
  onSyncChanged(cb: () => void): Promise<() => void>;
}

export interface ListenShell {
  prepare(ficId: number): Promise<ListenReady>;
  start(ready: { path: string; voice: string }, at: { chapter: number; block: number; char: number }, speed: number): void;
  act(what: ListenAct): void;
  speed(speed: number): void;
  now(): ListenNow;
  place(): ListenPlace | null;
  onChanged(cb: (now: ListenNow) => void): () => void;
  voiceGet(url: string, bytes: number): void;
  onVoice(cb: (step: VoiceStep) => void): () => void;
  voiceUnpack(): Promise<string>;
}

export interface SiteWindow {
  open(url: string, title: string): Promise<void>;
  read(): Promise<SiteRead>;
  // The same for a page with a list of fics: the person's own list, or a series.
  readList(): Promise<OwnListRead>;
  show(show: boolean): Promise<void>;
  close(): Promise<void>;
  // Calls cb when the person closes the site window (or presses Cancel on the phone) while it is in front.
  onCancelled(cb: () => void): Promise<() => void>;
}
