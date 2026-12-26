import { invoke } from '@tauri-apps/api/core';
import { androidBridge } from '../lib/platform';
import type { Backend, DropEvent } from './backend';
import { createBackend } from './tauri';

const NO_READER = 'No app on this phone can open EPUB files yet. Install a reading app, or use Share.';
const SAVE_FAILED = 'The copy could not be saved. Try again.';

type SaveOutcome = 'saved' | 'cancelled' | 'failed';

// Resolves with what the shell reports after its save screen closes. The listener is added before the bridge call,
// so an answer that comes back at once is not missed.
function awaitSave(path: string, name: string): Promise<SaveOutcome> {
  return new Promise<SaveOutcome>((resolve, reject) => {
    const onSaved = (e: Event) => {
      window.removeEventListener('atlas-saved', onSaved);
      const detail = (e as CustomEvent<unknown>).detail;
      resolve(detail === 'saved' || detail === 'cancelled' ? detail : 'failed');
    };
    window.addEventListener('atlas-saved', onSaved);
    try {
      androidBridge().saveBook(path, name);
    } catch (err) {
      window.removeEventListener('atlas-saved', onSaved);
      reject(err);
    }
  });
}

// The phone backend: the same commands as the desktop, with the picker, opening, sharing and saving handled by the
// shell. Picked files come back through take_incoming once the shell has copied them and says so.
export function createAndroidBackend(): Backend {
  const base = createBackend();
  return {
    ...base,

    async pickFiles() {
      androidBridge().pickFiles();
      return null;
    },

    async pickFolder() {
      androidBridge().pickFolder();
      return null;
    },

    // Files arrive when the shell says so, once at start, and when the page comes back into view. Checks run one
    // after another, so two batches reach the callback in the order they were copied.
    async onFileDrop(cb) {
      let open = true;
      let queue: Promise<void> = Promise.resolve();
      const take = () => {
        queue = queue
          .then(async () => {
            if (!open) return;
            const paths = await invoke<string[]>('take_incoming');
            if (open && paths.length > 0) cb({ kind: 'drop', paths } satisfies DropEvent);
          })
          .catch((e: unknown) => console.error('The incoming files could not be taken', e));
      };
      const onIncoming = () => take();
      const onVisible = () => {
        if (document.visibilityState === 'visible') take();
      };
      window.addEventListener('atlas-incoming', onIncoming);
      document.addEventListener('visibilitychange', onVisible);
      take();
      return () => {
        open = false;
        window.removeEventListener('atlas-incoming', onIncoming);
        document.removeEventListener('visibilitychange', onVisible);
      };
    },

    async openFic(id) {
      const path = await invoke<string>('make_copy', { id });
      if (!androidBridge().openBook(path)) throw new Error(NO_READER);
    },

    async shareFic(id) {
      const path = await invoke<string>('make_copy', { id });
      androidBridge().shareBook(path);
    },

    async saveCopy(id, suggestedName) {
      const path = await invoke<string>('make_copy', { id });
      const outcome = await awaitSave(path, suggestedName);
      if (outcome === 'saved') return true;
      if (outcome === 'cancelled') return false;
      throw new Error(SAVE_FAILED);
    },
  };
}
