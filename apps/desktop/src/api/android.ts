import { ANSWERS_NAME } from '../lib/answersFile';
import { invoke } from '@tauri-apps/api/core';
import { readSiteExpression, READ_LIST_SCRIPT, READ_SITE_SCRIPT } from '../lib/readSite';
import { androidBridge } from '../lib/platform';
import { androidListen } from './androidListen';
import type { Backend, DropEvent, HomeWifi, HomeWifiPick, SiteWindow } from './backend';
import type { OwnListRead, SiteRead } from './types';
import { createBackend } from './tauri';

const NO_READER = 'No app on this phone can open EPUB files yet. Install a reading app, or use Share.';
const SAVE_FAILED = 'The copy could not be saved. Try again.';
const SITE_NO_ANSWER = 'The site did not answer. Try again.';
const SITE_READER_MISSING = 'The site reader is not in this build.';
const FONTS_MISSING = 'Fonts cannot be picked on this phone yet.';
const LINK_MISSING = 'This link cannot be opened on this phone yet.';

// A font pick waits here. Its files come through take_incoming like any picked files, but they are handed to the
// picker's caller instead of starting an import.
let fontWaiter: ((paths: string[]) => void) | null = null;
// How long one read waits for the page to answer, the same limit as the desktop.
const SITE_ANSWER_MS = 6000;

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

// Runs a script in the site window. The shell answers with an event.
function askSite<T>(script: string | null): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    if (script === null) {
      reject(new Error(SITE_READER_MISSING));
      return;
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    const onSite = (e: Event) => {
      window.removeEventListener('atlas-site', onSite);
      clearTimeout(timer);
      const detail = (e as CustomEvent<unknown>).detail;
      if (typeof detail !== 'string') {
        reject(new Error(SITE_NO_ANSWER));
        return;
      }
      try {
        resolve(JSON.parse(detail) as T);
      } catch {
        reject(new Error(SITE_NO_ANSWER));
      }
    };
    window.addEventListener('atlas-site', onSite);
    timer = setTimeout(() => {
      window.removeEventListener('atlas-site', onSite);
      reject(new Error(SITE_NO_ANSWER));
    }, SITE_ANSWER_MS);
    try {
      androidBridge().siteRead(readSiteExpression(script));
    } catch (err) {
      window.removeEventListener('atlas-site', onSite);
      clearTimeout(timer);
      reject(err);
    }
  });
}

// The site window on the phone: the shell shows the page in front and answers each read with an event.
export const androidSite: SiteWindow = {
  async open(url, title) {
    androidBridge().siteOpen(url, title);
  },

  read: () => askSite<SiteRead>(READ_SITE_SCRIPT),
  readList: () => askSite<OwnListRead>(READ_LIST_SCRIPT),

  async show(show) {
    androidBridge().siteShow(show);
  },

  async close() {
    androidBridge().siteClose();
  },

  async onCancelled(cb) {
    const onCancel = () => cb();
    window.addEventListener('atlas-site-cancelled', onCancel);
    return () => window.removeEventListener('atlas-site-cancelled', onCancel);
  },
};

// Asks the shell something about the home Wi-Fi and waits for its answer. Android's own pages can come in between.
function homeWifiAnswer(ask: () => void): Promise<string> {
  return new Promise((resolve) => {
    window.addEventListener('atlas-home-wifi', (e) => resolve(String((e as CustomEvent<unknown>).detail)), { once: true });
    ask();
  });
}

// The phone backend: the same commands as the desktop, with the picker, opening, sharing and saving handled by the
// shell. Picked files come back through take_incoming once the shell has copied them and says so.
export function createAndroidBackend(): Backend {
  const base = createBackend();
  return {
    ...base,
    listenShell: async () => androidListen(window.AtlasAndroid),

    async pickFiles() {
      androidBridge().pickFiles();
      return null;
    },

    async pickFolder() {
      androidBridge().pickFolder();
      return null;
    },

    // Resolves with the picked paths when the files arrive. A cancelled pick arrives as an empty list, when the page
    // comes back into view.
    pickFonts() {
      return new Promise<string[] | null>((resolve, reject) => {
        const pick = androidBridge().pickFonts;
        if (typeof pick !== 'function') {
          reject(new Error(FONTS_MISSING));
          return;
        }
        fontWaiter = resolve;
        try {
          pick.call(androidBridge());
        } catch (err) {
          fontWaiter = null;
          reject(err);
        }
      });
    },

    async openUrl(url) {
      const open = androidBridge().openUrl;
      if (typeof open !== 'function') throw new Error(LINK_MISSING);
      if (!open.call(androidBridge(), url)) throw new Error(LINK_MISSING);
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
            if (fontWaiter) {
              const waiting = fontWaiter;
              fontWaiter = null;
              waiting(paths);
              return;
            }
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

    async exportAnswers() {
      const path = await invoke<string>('export_answers', { destPath: null });
      const outcome = await awaitSave(path, ANSWERS_NAME);
      if (outcome === 'saved') return true;
      if (outcome === 'cancelled') return false;
      throw new Error('The answers could not be saved. Try again.');
    },

    // Shared links arrive as text. They are taken at start, when the shell says so (atlas-links), and when the page
    // comes back into view, the same as files.
    async onLinksShared(cb) {
      const take = () => {
        const text = androidBridge().takeLinks();
        if (text) cb(text);
      };
      const onShared = () => take();
      const onVisible = () => {
        if (document.visibilityState === 'visible') take();
      };
      window.addEventListener('atlas-links', onShared);
      document.addEventListener('visibilitychange', onVisible);
      take();
      return () => {
        window.removeEventListener('atlas-links', onShared);
        document.removeEventListener('visibilitychange', onVisible);
      };
    },

    async homeSyncOn() {
      return androidBridge().homeSyncOn?.() ?? null;
    },
    async homeSyncSet(on) {
      androidBridge().homeSync?.(on);
    },
    async homeWifi() {
      const json = androidBridge().homeWifi?.();
      return json ? (JSON.parse(json) as HomeWifi) : null;
    },
    homeWifiPick: () => homeWifiAnswer(() => androidBridge().homeWifiPick?.()) as Promise<HomeWifiPick>,
    homeWifiAllow: async () => void (await homeWifiAnswer(() => androidBridge().homeWifiAllow?.())),
    async homeWifiClear() {
      androidBridge().homeWifiClear?.();
    },
    // The job stops itself while no PC is paired, so a new pairing starts it again.
    async syncPair(address, code) {
      const peer = await base.syncPair(address, code);
      const bridge = androidBridge();
      if (bridge.homeSyncOn?.()) bridge.homeSync?.(true);
      return peer;
    },

    site: androidSite,
  };
}
