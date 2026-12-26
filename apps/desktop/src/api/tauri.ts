import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import type { Backend, DropEvent } from './backend';
import type { ImportProgress } from './types';

// The real backend: each method is one Tauri command, named as in spec-app-contract.md.
export function createBackend(): Backend {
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
  };
}
