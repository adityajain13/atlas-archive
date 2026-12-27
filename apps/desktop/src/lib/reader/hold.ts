// Holding a word in the reader (spec-typos.md). A touch that stays still for HOLD_MS opens the fix sheet. The timing is
// kept apart from the page so it can be tested alone: the clock is passed in.

export const HOLD_MS = 450;
// A finger may wander this far (in screen pixels) and still count as holding still.
export const HOLD_SLOP = 8;

export interface Point {
  x: number;
  y: number;
}

export interface HoldClock {
  set(fn: () => void, ms: number): unknown;
  clear(handle: unknown): void;
}

export interface Hold {
  down(p: Point): void;
  move(p: Point): void;
  // Ends the press. Returns true when the hold fired: that tap must not turn the page or show the bars.
  up(): boolean;
  cancel(): void;
}

const realClock: HoldClock = {
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
};

export function createHold(onHold: (p: Point) => void, clock: HoldClock = realClock, ms = HOLD_MS, slop = HOLD_SLOP): Hold {
  let start: Point | null = null;
  let timer: unknown = null;
  let fired = false;

  const stopTimer = () => {
    if (timer !== null) clock.clear(timer);
    timer = null;
  };

  return {
    down(p) {
      stopTimer();
      fired = false;
      start = p;
      timer = clock.set(() => {
        timer = null;
        fired = true;
        onHold(p);
      }, ms);
    },
    move(p) {
      // Once the sheet is open the finger may move; only a wander before that cancels the hold.
      if (!start || fired) return;
      if (Math.hypot(p.x - start.x, p.y - start.y) > slop) {
        stopTimer();
        start = null;
      }
    },
    up() {
      const was = fired;
      stopTimer();
      start = null;
      fired = false;
      return was;
    },
    cancel() {
      stopTimer();
      start = null;
      fired = false;
    },
  };
}

// The part of a sentence that a word takes, as the textarea counts it (UTF-16 units). The backend counts code points, so
// the start is converted: an emoji before the word is one code point and two units.
export function wordRange(sentence: string, wordStartCodePoints: number, word: string): { start: number; end: number } {
  const start = Array.from(sentence).slice(0, wordStartCodePoints).join('').length;
  return { start, end: start + word.length };
}
