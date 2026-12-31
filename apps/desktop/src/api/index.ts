import type { Backend } from './backend';
import { FAST_PACE, REAL_PACE, type Pace } from '../lib/fetcher';
import { hasNativeShell, hasTauri, isAndroid } from '../lib/platform';

export type { Backend } from './backend';
export * from './types';

// Inside the phone shell the phone backend runs. Inside Tauri on the desktop the real commands run. Anywhere else (the
// browser, tests) the in-memory mock runs. Each backend is loaded only by its own dynamic import, so the others are
// never fetched.
const tauri = hasTauri();

let backend: Promise<Backend> | null = null;
// Set once loaded. Covers are drawn only after a list has arrived, so it is there by then.
let ready: Backend | null = null;

// The page can start before the app has opened the library, and a command sent then fails. So the first one waits.
async function whenOpen(b: Backend): Promise<Backend> {
  const { invoke } = await import('@tauri-apps/api/core');
  await invoke('app_ready').catch(() => {});
  return b;
}

function load(): Promise<Backend> {
  if (!backend) {
    backend =
      isAndroid() && tauri
        ? import('./android').then(async (m) => whenOpen(m.createAndroidBackend()))
        : tauri
          ? import('./tauri').then(async (m) => whenOpen(m.createBackend()))
          : import('./mock').then((m) => m.createMockBackend());
    void backend.then((b) => {
      ready = b;
    });
  }
  return backend;
}

// Every screen reaches the app only through this object.
export const api: Backend & {
  // Whether the Share button belongs on a fic page. Only the phone has a share sheet.
  canShare: boolean;
} = {
  canShare: isAndroid(),
  listFics: async () => (await load()).listFics(),
  getFic: async (id) => (await load()).getFic(id),
  updateFic: async (id, patch) => (await load()).updateFic(id, patch),
  setReadingStatus: async (ids, status) => (await load()).setReadingStatus(ids, status),
  removeFic: async (id) => (await load()).removeFic(id),
  putBackFic: async (id) => (await load()).putBackFic(id),
  deleteFic: async (id) => (await load()).deleteFic(id),
  listenShell: async () => (await load()).listenShell(),
  shelve: async (ids, shelf, on) => (await load()).shelve(ids, shelf, on),
  renameShelf: async (from, to) => (await load()).renameShelf(from, to),
  searchAll: async (query, run) => (await load()).searchAll(query, run),
  onSearchFound: async (cb) => (await load()).onSearchFound(cb),
  backupState: async () => (await load()).backupState(),
  backupNow: async () => (await load()).backupNow(),
  backupPickFolder: async () => (await load()).backupPickFolder(),
  backupOff: async () => (await load()).backupOff(),
  onBackupChanged: async (cb) => (await load()).onBackupChanged(cb),
  restorePick: async () => (await load()).restorePick(),
  restoreStart: async () => (await load()).restoreStart(),
  restoreDrop: async () => (await load()).restoreDrop(),
  listReview: async (ficId) => (await load()).listReview(ficId),
  listCuts: async (ficId) => (await load()).listCuts(ficId),
  fixesList: async (ficId) => (await load()).fixesList(ficId),
  fixesAnswer: async (items, apply) => (await load()).fixesAnswer(items, apply),
  editSentenceAt: async (ficId, spot) => (await load()).editSentenceAt(ficId, spot),
  editSave: async (ficId, spot, old, next) => (await load()).editSave(ficId, spot, old, next),
  editEverywhere: async (ficId, old, next) => (await load()).editEverywhere(ficId, old, next),
  editCut: async (ficId, span) => (await load()).editCut(ficId, span),
  editRemove: async (ficId, id) => (await load()).editRemove(ficId, id),
  fixEdit: async (ficId, key, line, text) => (await load()).fixEdit(ficId, key, line, text),
  spelling: async () => (await load()).spelling(),
  spellingSet: async (canadian) => (await load()).spellingSet(canadian),
  answer: async (items, decision) => (await load()).answer(items, decision),
  answerEach: async (picks) => (await load()).answerEach(picks),
  acceptGuesses: async (items) => (await load()).acceptGuesses(items),
  undoLastAnswer: async () => (await load()).undoLastAnswer(),
  listFandoms: async () => (await load()).listFandoms(),
  setFandomColour: async (id, colour) => (await load()).setFandomColour(id, colour),
  renameFandom: async (id, name) => (await load()).renameFandom(id, name),
  mergeFandoms: async (ids, name) => (await load()).mergeFandoms(ids, name),
  unmergeFandom: async (name) => (await load()).unmergeFandom(name),
  importPaths: async (paths) => (await load()).importPaths(paths),
  cancelImport: async (job) => (await load()).cancelImport(job),
  useNewerCopy: async (token) => (await load()).useNewerCopy(token),
  discardNewerCopy: async (token) => (await load()).discardNewerCopy(token),
  saveCopy: async (id, name) => (await load()).saveCopy(id, name),
  exportAnswers: async () => (await load()).exportAnswers(),
  openFic: async (id) => (await load()).openFic(id),
  shareFic: async (id) => (await load()).shareFic(id),
  openSource: async (id) => (await load()).openSource(id),
  onImportProgress: async (cb) => (await load()).onImportProgress(cb),
  onLibraryChanged: async (cb) => (await load()).onLibraryChanged(cb),
  onRecheck: async (cb) => (await load()).onRecheck(cb),
  pickFiles: async () => (await load()).pickFiles(),
  pickFolder: async () => (await load()).pickFolder(),
  onFileDrop: async (cb) => (await load()).onFileDrop(cb),
  assetUrl: (path) => (path.startsWith('data:') || !ready ? path : ready.assetUrl(path)),
  parseLinks: async (text) => (await load()).parseLinks(text),
  fetchBegin: async (url) => (await load()).fetchBegin(url),
  fetchPage: async (key, pageUrl, html) => (await load()).fetchPage(key, pageUrl, html),
  fetchDrop: async (key) => (await load()).fetchDrop(key),
  readList: async (html, pageUrl) => (await load()).readList(html, pageUrl),
  wantedAdd: async (fics, read) => (await load()).wantedAdd(fics, read),
  readSummary: async (html, number) => (await load()).readSummary(html, number),
  site: {
    open: async (url, title) => (await load()).site.open(url, title),
    read: async () => (await load()).site.read(),
    readList: async () => (await load()).site.readList(),
    show: async (show) => (await load()).site.show(show),
    close: async () => (await load()).site.close(),
    onCancelled: async (cb) => (await load()).site.onCancelled(cb),
  },
  onLinksShared: async (cb) => (await load()).onLinksShared(cb),
  syncState: async () => (await load()).syncState(),
  syncNow: async () => (await load()).syncNow(),
  syncForget: async (peerId) => (await load()).syncForget(peerId),
  syncAnswerRemoval: async (ficId, remove) => (await load()).syncAnswerRemoval(ficId, remove),
  syncSetDeviceName: async (name) => (await load()).syncSetDeviceName(name),
  syncStartPairing: async () => (await load()).syncStartPairing(),
  syncStopPairing: async () => (await load()).syncStopPairing(),
  syncSetStartWithWindows: async (on) => (await load()).syncSetStartWithWindows(on),
  syncFind: async () => (await load()).syncFind(),
  syncPair: async (address, code) => (await load()).syncPair(address, code),
  homeSyncOn: async () => (await load()).homeSyncOn(),
  homeSyncSet: async (on) => (await load()).homeSyncSet(on),
  homeWifi: async () => (await load()).homeWifi(),
  homeWifiPick: async () => (await load()).homeWifiPick(),
  homeWifiAllow: async () => (await load()).homeWifiAllow(),
  homeWifiClear: async () => (await load()).homeWifiClear(),
  onSyncChanged: async (cb) => (await load()).onSyncChanged(cb),
  readerOpen: async (id) => (await load()).readerOpen(id),
  readerChapter: async (id, chapter) => (await load()).readerChapter(id, chapter),
  readerSaveSpot: async (id, spot, atEnd) => (await load()).readerSaveSpot(id, spot, atEnd),
  readerSearch: async (id, query) => (await load()).readerSearch(id, query),
  bookmarkAdd: async (id, spot, note) => (await load()).bookmarkAdd(id, spot, note),
  bookmarkUpdate: async (id, bookmarkId, note) => (await load()).bookmarkUpdate(id, bookmarkId, note),
  bookmarkRemove: async (id, bookmarkId) => (await load()).bookmarkRemove(id, bookmarkId),
  fontsList: async () => (await load()).fontsList(),
  fontsAdd: async (paths) => (await load()).fontsAdd(paths),
  fontsRemove: async (id) => (await load()).fontsRemove(id),
  openUrl: async (url) => (await load()).openUrl(url),
  pickFonts: async () => (await load()).pickFonts(),
  checksDue: async (paired) => (await load()).checksDue(paired),
  checkNow: async (id) => (await load()).checkNow(id),
  checkPage: async (id, url, html) => (await load()).checkPage(id, url, html),
  checkFailed: async (id, reason) => (await load()).checkFailed(id, reason),
  onChecksTick: async (cb) => (await load()).onChecksTick(cb),
  wantedList: async () => (await load()).wantedList(),
  wantedNext: async (skip, resting) => (await load()).wantedNext(skip, resting),
  wantedDone: async (key) => (await load()).wantedDone(key),
  wantedFailed: async (key, reason, gone) => (await load()).wantedFailed(key, reason, gone),
  foundElsewhere: async (ficId, url) => (await load()).foundElsewhere(ficId, url),
  wantedLink: async (key, url) => (await load()).wantedLink(key, url),
  wantedUsePdf: async (key) => (await load()).wantedUsePdf(key),
  wantedRemove: async (key) => (await load()).wantedRemove(key),
  wantedRetry: async () => (await load()).wantedRetry(),
  onWantedChanged: async (cb) => (await load()).onWantedChanged(cb),
  koboState: async () => (await load()).koboState(),
  koboSync: async () => (await load()).koboSync(),
  koboCancel: async () => (await load()).koboCancel(),
  onKoboChanged: async (cb) => (await load()).onKoboChanged(cb),
};

// How fast a fetch waits and checks. The real site pace on the desktop and the phone; the browser mock runs quicker so
// a fetch can be watched through.
export function fetchPace(): Pace {
  return hasNativeShell() ? REAL_PACE : FAST_PACE;
}
