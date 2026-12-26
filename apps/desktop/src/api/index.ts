import type { Backend } from './backend';
import { hasTauri, isAndroid } from '../lib/platform';

export type { Backend } from './backend';
export * from './types';

// Inside the phone shell the phone backend runs. Inside Tauri on the desktop the real commands run. Anywhere else (the
// browser, tests) the in-memory mock runs. Each backend is loaded only by its own dynamic import, so the others are
// never fetched.
const tauri = hasTauri();

let backend: Promise<Backend> | null = null;
// Set once loaded. Covers are drawn only after a list has arrived, so it is there by then.
let ready: Backend | null = null;

function load(): Promise<Backend> {
  if (!backend) {
    backend =
      isAndroid() && tauri
        ? import('./android').then((m) => m.createAndroidBackend())
        : tauri
          ? import('./tauri').then((m) => m.createBackend())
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
  saveCopy: async (id, name) => (await load()).saveCopy(id, name),
  openFic: async (id) => (await load()).openFic(id),
  shareFic: async (id) => (await load()).shareFic(id),
  openSource: async (id) => (await load()).openSource(id),
  libraryInfo: async () => (await load()).libraryInfo(),
  onImportProgress: async (cb) => (await load()).onImportProgress(cb),
  onLibraryChanged: async (cb) => (await load()).onLibraryChanged(cb),
  pickFiles: async () => (await load()).pickFiles(),
  pickFolder: async () => (await load()).pickFolder(),
  onFileDrop: async (cb) => (await load()).onFileDrop(cb),
  assetUrl: (path) => (path.startsWith('data:') || !ready ? path : ready.assetUrl(path)),
};
