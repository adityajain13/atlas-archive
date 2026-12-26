import type { Backend } from './backend';

export type { Backend } from './backend';
export * from './types';

// Inside Tauri the real commands run. Anywhere else (the browser, tests) the in-memory mock runs. The mock is loaded
// only by the dynamic import below, so the Tauri path never needs it.
const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

let backend: Promise<Backend> | null = null;
// Set once loaded. Covers are drawn only after a list has arrived, so it is there by then.
let ready: Backend | null = null;

function load(): Promise<Backend> {
  if (!backend) {
    backend = inTauri
      ? import('./tauri').then((m) => m.createBackend())
      : import('./mock').then((m) => m.createMockBackend());
    void backend.then((b) => {
      ready = b;
    });
  }
  return backend;
}

// Every screen reaches the app only through this object.
export const api: Backend = {
  listFics: async () => (await load()).listFics(),
  getFic: async (id) => (await load()).getFic(id),
  updateFic: async (id, patch) => (await load()).updateFic(id, patch),
  setReadingStatus: async (ids, status) => (await load()).setReadingStatus(ids, status),
  removeFic: async (id) => (await load()).removeFic(id),
  putBackFic: async (id) => (await load()).putBackFic(id),
  listReview: async (ficId) => (await load()).listReview(ficId),
  listCuts: async (ficId) => (await load()).listCuts(ficId),
  answer: async (items, decision) => (await load()).answer(items, decision),
  acceptGuesses: async (items) => (await load()).acceptGuesses(items),
  undoLastAnswer: async () => (await load()).undoLastAnswer(),
  listFandoms: async () => (await load()).listFandoms(),
  setFandomColour: async (id, colour) => (await load()).setFandomColour(id, colour),
  renameFandom: async (id, name) => (await load()).renameFandom(id, name),
  importPaths: async (paths) => (await load()).importPaths(paths),
  cancelImport: async (job) => (await load()).cancelImport(job),
  useNewerCopy: async (token) => (await load()).useNewerCopy(token),
  discardNewerCopy: async (token) => (await load()).discardNewerCopy(token),
  exportFic: async (id, destPath) => (await load()).exportFic(id, destPath),
  openFic: async (id) => (await load()).openFic(id),
  openSource: async (id) => (await load()).openSource(id),
  libraryInfo: async () => (await load()).libraryInfo(),
  onImportProgress: async (cb) => (await load()).onImportProgress(cb),
  onLibraryChanged: async (cb) => (await load()).onLibraryChanged(cb),
  pickFiles: async () => (await load()).pickFiles(),
  pickFolder: async () => (await load()).pickFolder(),
  pickSavePath: async (name) => (await load()).pickSavePath(name),
  onFileDrop: async (cb) => (await load()).onFileDrop(cb),
  assetUrl: (path) => (path.startsWith('data:') || !ready ? path : ready.assetUrl(path)),
};
