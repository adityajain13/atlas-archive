import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import type { Backend, DropEvent, SiteWindow } from './backend';
import type { FetchStep, FoundPc, ImportProgress, LinkView, SiteRead, SummaryFound, SyncPeer, SyncState } from './types';

// The site window, driven by the desktop's commands. read() runs the reader script in the window (in Rust) and parses
// the JSON string it returns. A closed window makes the command fail, which the fetch treats as a cancel.
export const tauriSite: SiteWindow = {
  open: (url) => invoke('site_open', { url }),
  async read() {
    const json = await invoke<string>('site_read');
    return JSON.parse(json) as SiteRead;
  },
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
    listReview: (ficId) => invoke('list_review', { ficId: ficId ?? null }),
    listCuts: (ficId) => invoke('list_cuts', { ficId }),
    answer: (items, decision) => invoke('answer', { items, decision }),
    acceptGuesses: (items) => invoke('accept_guesses', { items }),
    undoLastAnswer: () => invoke('undo_last_answer'),
    listFandoms: () => invoke('list_fandoms'),
    setFandomColour: (id, colour) => invoke('set_fandom_colour', { id, colour }),
    renameFandom: (id, name) => invoke('rename_fandom', { id, name }),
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
    shareFic: async () => {
      throw new Error('Sharing is only on the phone.');
    },
    openFic: (id) => invoke('open_fic', { id }),
    openSource: (id) => invoke('open_source', { id }),
    libraryInfo: () => invoke('library_info'),
    onImportProgress: async (cb) => listen<ImportProgress>('import-progress', (e) => cb(e.payload)),
    onLibraryChanged: async (cb) => listen('library-changed', () => cb()),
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
    onSyncChanged: async (cb) => listen('sync-changed', () => cb()),
  };
}
