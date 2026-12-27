// Saves the reading spot without writing it on every scroll. While the person moves, a save goes out at most every
// 2 s; 400 ms after they stop, the last place is saved. Nothing is saved before the first restore has finished, or
// when the place did not change, so opening a fic never overwrites its spot with the start.
import type { Spot } from '../../api/types';

export const SAVE_EVERY_MS = 2000;
export const SAVE_AFTER_MS = 400;

export interface Place {
  spot: Spot;
  atEnd: boolean;
}

export function placeKey(p: Place): string {
  return `${p.spot.chapter}:${p.spot.block}:${p.spot.char}:${p.atEnd ? 1 : 0}`;
}

export interface Saver {
  // Called on each move with where the reader is now.
  moved(place: Place): void;
  // Saves now, when the place changed since the last save.
  flush(): void;
  // The first restore has finished. `place` is the spot now on screen; it counts as saved already.
  restored(place: Place | null): void;
  stop(): void;
}

export function createSaver(save: (place: Place) => void): Saver {
  let ready = false;
  let latest: Place | null = null;
  let savedKey: string | null = null;
  let lastSavedAt = Number.NEGATIVE_INFINITY;
  let quietTimer: ReturnType<typeof setTimeout> | null = null;
  let stepTimer: ReturnType<typeof setTimeout> | null = null;

  const clear = () => {
    if (quietTimer) clearTimeout(quietTimer);
    if (stepTimer) clearTimeout(stepTimer);
    quietTimer = null;
    stepTimer = null;
  };

  const commit = () => {
    if (!ready || !latest) return;
    const key = placeKey(latest);
    if (key === savedKey) return;
    savedKey = key;
    lastSavedAt = Date.now();
    save(latest);
  };

  return {
    moved(place) {
      latest = place;
      if (!ready) return;
      if (quietTimer) clearTimeout(quietTimer);
      quietTimer = setTimeout(() => {
        quietTimer = null;
        commit();
      }, SAVE_AFTER_MS);
      const wait = lastSavedAt + SAVE_EVERY_MS - Date.now();
      if (wait <= 0) commit();
      else if (!stepTimer) {
        stepTimer = setTimeout(() => {
          stepTimer = null;
          commit();
        }, wait);
      }
    },
    flush() {
      clear();
      commit();
    },
    restored(place) {
      ready = true;
      latest = place;
      savedKey = place ? placeKey(place) : null;
    },
    stop() {
      clear();
      commit();
      latest = null;
      ready = false;
    },
  };
}
