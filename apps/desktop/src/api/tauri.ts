import { ANSWERS_NAME } from '../lib/answersFile';
import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import type { Backend, DropEvent, SiteWindow } from './backend';
import type {
  Bookmark,
  FetchStep,
  FontRow,
  FontsAdded,
  FoundPc,
  ImportProgress,
  LinkView,
  ReaderBook,
  SearchResult,
  SiteRead,
  Spot,
  SummaryFound,
  SearchFound,
  BackupView,
  BackupInfo,
  SyncPeer,
  SyncState,
  ListView,
  OwnListRead,
  DueCheck,
  CheckStep,
  Wanted,
  KoboView,
} from './types';

// The site window, driven by the desktop's commands. read() runs the reader script in the window (in Rust) and parses
// the JSON string it returns. A closed window makes the command fail, which the fetch treats as a cancel.
const tauriSite: SiteWindow = {
  open: (url) => invoke('site_open', { url }),
  async read() {
    const json = await invoke<string>('site_read');
    return JSON.parse(json) as SiteRead;
  },
  readList: async () => JSON.parse(await invoke<string>('site_read_list')) as OwnListRead,
  show: (show) => invoke('site_show', { show }),
  close: () => invoke('site_close'),
  // The desktop has no cancel event: a closed window makes read() fail instead.
  onCancelled: async () => () => {},
};

// The real backend: each method is one Tauri command, named as in spec-app-contract.md.
export function createBackend(): Backend {
  // Minimised, the page's own timers slow down. The app sends a tick every second while the site window is open.
  void listen('site-tick', () => window.dispatchEvent(new Event('atlas-tick'))).catch(() => {});
  return {
    listFics: () => invoke('list_fics'),
    getFic: (id) => invoke('get_fic', { id }),
    updateFic: (id, patch) => invoke('update_fic', { id, patch }),
    setReadingStatus: (ids, status) => invoke('set_reading_status', { ids, status }),
    removeFic: (id) => invoke('remove_fic', { id }),
    putBackFic: (id) => invoke('put_back_fic', { id }),
    deleteFic: (id) => invoke('delete_fic', { id }),
    listenShell: async () => null,
    shelve: (ids, shelf, on) => invoke('shelve', { ids, shelf, on }),
    renameShelf: (from, to) => invoke('rename_shelf', { from, to }),
    searchAll: (query, run) => invoke('search_all', { query, run }),
    onSearchFound: async (cb) => listen<SearchFound>('search-found', (e) => cb(e.payload)),
    backupState: () => invoke<BackupView>('backup_state'),
    backupNow: () => invoke('backup_now'),
    backupPickFolder: () => invoke<boolean>('backup_pick_folder'),
    backupOff: () => invoke('backup_off'),
    onBackupChanged: async (cb) => listen('backup-changed', () => cb()),
    restorePick: () => invoke<BackupInfo | null>('restore_pick'),
    restoreStart: () => invoke('restore_start'),
    restoreDrop: () => invoke('restore_drop'),
    listReview: (ficId) => invoke('list_review', { ficId: ficId ?? null }),
    listCuts: (ficId) => invoke('list_cuts', { ficId }),
    fixesList: (ficId) => invoke('fixes_list', { ficId: ficId ?? null }),
    fixesAnswer: (items, apply) => invoke('fixes_answer', { items, apply }),
    editSentenceAt: (ficId, spot) => invoke('edit_sentence_at', { ficId, chapter: spot.chapter, block: spot.block, char: spot.char }),
    editSave: (ficId, spot, sentenceOld, sentenceNew) =>
      invoke('edit_save', { ficId, chapter: spot.chapter, block: spot.block, char: spot.char, sentenceOld, sentenceNew }),
    editEverywhere: (ficId, old, next) => invoke('edit_everywhere', { ficId, old, new: next }),
    editCut: (ficId, span) => invoke('edit_cut', { ficId, span }),
    editRemove: (ficId, id) => invoke('edit_remove', { ficId, id }),
    fixEdit: (ficId, key, line, text) => invoke('fix_edit', { ficId, key, line, text }),
    spelling: () => invoke('spelling'),
    spellingSet: (canadian) => invoke('spelling_set', { canadian }),
    answer: (items, decision) => invoke('answer', { items, decision }),
    answerEach: (picks) => invoke('answer_each', { picks }),
    acceptGuesses: (items) => invoke('accept_guesses', { items }),
    undoLastAnswer: () => invoke('undo_last_answer'),
    listFandoms: () => invoke('list_fandoms'),
    setFandomColour: (id, colour) => invoke('set_fandom_colour', { id, colour }),
    renameFandom: (id, name) => invoke('rename_fandom', { id, name }),
    mergeFandoms: (ids, name) => invoke('merge_fandoms', { ids, name }),
    unmergeFandom: (name) => invoke('unmerge_fandom', { name }),
    importPaths: (paths) => invoke('import_paths', { paths }),
    cancelImport: (job) => invoke('cancel_import', { job }),
    useNewerCopy: (token) => invoke('use_newer_copy', { token }),
    discardNewerCopy: (token) => invoke('discard_newer_copy', { token }),
    async saveCopy(id, suggestedName) {
      const destPath = await invoke<string | null>('pick_export_path', { suggested: suggestedName });
      if (!destPath) return false;
      await invoke('export_fic', { id, destPath });
      return true;
    },
    async exportAnswers() {
      const destPath = await invoke<string | null>('pick_export_path', { suggested: ANSWERS_NAME });
      if (!destPath) return false;
      await invoke('export_answers', { destPath });
      return true;
    },
    shareFic: async () => {
      throw new Error('Sharing is only on the phone.');
    },
    openFic: (id) => invoke('open_fic', { id }),
    openSource: (id) => invoke('open_source', { id }),
    onImportProgress: async (cb) => listen<ImportProgress>('import-progress', (e) => cb(e.payload)),
    onLibraryChanged: async (cb) => listen('library-changed', () => cb()),
    onRecheck: async (cb) => listen<{ done: number; total: number }>('recheck-progress', (e) => cb(e.payload)),
    pickFiles: () => invoke('pick_import_paths', { folder: false }),
    pickFolder: () => invoke('pick_import_paths', { folder: true }),
    async onFileDrop(cb) {
      return getCurrentWebview().onDragDropEvent((event) => {
        const p = event.payload;
        if (p.type === 'drop') cb({ kind: 'drop', paths: p.paths } satisfies DropEvent);
        else if (p.type === 'leave') cb({ kind: 'leave' });
        else if (p.type === 'enter') cb({ kind: 'enter' });
      });
    },
    assetUrl: (path) => convertFileSrc(path),
    parseLinks: (text) => invoke<LinkView[]>('parse_links', { text }),
    fetchBegin: (url) => invoke<FetchStep>('fetch_begin', { url }),
    fetchPage: (key, pageUrl, html) => invoke<FetchStep>('fetch_page', { key, pageUrl, html }),
    fetchDrop: (key) => invoke('fetch_drop', { key }),
    readList: (html, pageUrl) => invoke<ListView>('read_list', { html, pageUrl }),
    wantedAdd: (fics, read) => invoke<number>('wanted_add', { fics, read }),
    readSummary: (html, number) => invoke<SummaryFound>('read_summary', { html, number }),
    site: tauriSite,
    // Links from the browser extension wait in a folder. They are taken at start and when the app says more came.
    async onLinksShared(cb) {
      const take = async () => {
        const text = await invoke<string>('take_links');
        if (text) cb(text);
      };
      const off = await listen('links-waiting', () => void take().catch(() => {}));
      await take().catch(() => {});
      return off;
    },
    readerOpen: (id) => invoke<ReaderBook>('reader_open', { id }),
    readerChapter: (id, chapter) => invoke<string>('reader_chapter', { id, chapter }),
    readerSaveSpot: (id, spot: Spot, atEnd) => invoke('reader_save_spot', { id, spot, atEnd }),
    readerSearch: (id, query) => invoke<SearchResult>('reader_search', { id, query }),
    bookmarkAdd: (id, spot: Spot, note) => invoke<Bookmark>('bookmark_add', { id, spot, note }),
    bookmarkUpdate: (id, bookmarkId, note) => invoke('bookmark_update', { id, bookmarkId, note }),
    bookmarkRemove: (id, bookmarkId) => invoke('bookmark_remove', { id, bookmarkId }),
    fontsList: () => invoke<FontRow[]>('fonts_list'),
    fontsAdd: (paths) => invoke<FontsAdded>('fonts_add', { paths }),
    fontsRemove: (id) => invoke('fonts_remove', { id }),
    openUrl: (url) => invoke('open_url', { url }),
    checksDue: (paired) => invoke<DueCheck[]>('checks_due', { paired }),
    checkNow: (id) => invoke<DueCheck>('check_now', { ficId: id }),
    checkPage: (id, pageUrl, html) => invoke<CheckStep>('check_page', { ficId: id, pageUrl, html }),
    checkFailed: (id, reason) => invoke('check_failed', { ficId: id, reason }),
    onChecksTick: async (cb) => listen('checks-tick', () => cb()),
    wantedList: () => invoke<Wanted[]>('wanted_list'),
    wantedNext: (skip, resting) => invoke<Wanted | null>('wanted_next', { skip, resting }),
    wantedDone: (key) => invoke('wanted_done', { key }),
    wantedFailed: async (key, reason, gone) => {
      const r = await invoke<{ used_pdf: number | null }>('wanted_failed', { key, reason, gone });
      return { usedPdf: r.used_pdf };
    },
    foundElsewhere: (ficId, url) => invoke('found_elsewhere', { ficId, url }),
    wantedLink: (key, url) => invoke<Wanted>('wanted_link', { key, url }),
    wantedUsePdf: (key) => invoke<number>('wanted_use_pdf', { key }),
    wantedRemove: (key) => invoke('wanted_remove', { key }),
    wantedRetry: () => invoke('wanted_retry'),
    onWantedChanged: async (cb) => listen('wanted-changed', () => cb()),
    koboState: () => invoke<KoboView>('kobo_state'),
    koboSync: () => invoke('kobo_sync'),
    koboCancel: () => invoke('kobo_cancel'),
    onKoboChanged: async (cb) => listen('kobo-changed', () => cb()),
    pickFonts: () => invoke<string[] | null>('pick_font_paths'),
    syncState: () => invoke<SyncState>('sync_state'),
    syncNow: () => invoke('sync_now'),
    syncForget: (peerId) => invoke('sync_forget', { peerId }),
    syncAnswerRemoval: (ficId, remove) => invoke('sync_answer_removal', { ficId, remove }),
    syncSetDeviceName: (name) => invoke('sync_set_device_name', { name }),
    syncStartPairing: () => invoke('sync_start_pairing'),
    syncStopPairing: () => invoke('sync_stop_pairing'),
    syncSetStartWithWindows: (on) => invoke('sync_set_start_with_windows', { on }),
    syncFind: () => invoke<FoundPc[]>('sync_find'),
    syncPair: (address, code) => invoke<SyncPeer>('sync_pair', { address, code }),
    homeSyncOn: async () => null,
    homeSyncSet: async () => {},
    homeWifi: async () => null,
    homeWifiPick: async () => 'no_wifi',
    homeWifiAllow: async () => {},
    homeWifiClear: async () => {},
    onSyncChanged: async (cb) => listen('sync-changed', () => cb()),
  };
}
