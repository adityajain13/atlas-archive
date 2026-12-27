import { describe, expect, it, vi } from 'vitest';
import { createHold, HOLD_MS, wordRange, type HoldClock } from './hold';

// A clock the test moves by hand: set() queues a call, clear() drops it, tick() runs what is due.
function fakeClock() {
  let now = 0;
  let next = 1;
  const due = new Map<number, { at: number; fn: () => void }>();
  const clock: HoldClock = {
    set(fn, ms) {
      const id = next++;
      due.set(id, { at: now + ms, fn });
      return id;
    },
    clear(handle) {
      due.delete(handle as number);
    },
  };
  return {
    clock,
    tick(ms: number) {
      now += ms;
      for (const [id, t] of [...due]) {
        if (t.at <= now) {
          due.delete(id);
          t.fn();
        }
      }
    },
  };
}

describe('hold a word', () => {
  it('opens after 450 ms of holding still', () => {
    const f = fakeClock();
    const onHold = vi.fn();
    const hold = createHold(onHold, f.clock);
    hold.down({ x: 10, y: 10 });
    f.tick(HOLD_MS - 1);
    expect(onHold).not.toHaveBeenCalled();
    f.tick(1);
    expect(onHold).toHaveBeenCalledWith({ x: 10, y: 10 });
  });

  it('a finger that moves more than 8 px before the time is a scroll, not a hold', () => {
    const f = fakeClock();
    const onHold = vi.fn();
    const hold = createHold(onHold, f.clock);
    hold.down({ x: 0, y: 0 });
    hold.move({ x: 0, y: 9 });
    f.tick(1000);
    expect(onHold).not.toHaveBeenCalled();
    expect(hold.up()).toBe(false);
  });

  it('a wander of 8 px or less still counts as holding still', () => {
    const f = fakeClock();
    const onHold = vi.fn();
    const hold = createHold(onHold, f.clock);
    hold.down({ x: 0, y: 0 });
    hold.move({ x: 5, y: 6 }); // 7.8 px away
    f.tick(HOLD_MS);
    expect(onHold).toHaveBeenCalledTimes(1);
  });

  it('when the hold fired, lifting the finger reports it, so the tap does not turn the page', () => {
    const f = fakeClock();
    const hold = createHold(() => {}, f.clock);
    hold.down({ x: 1, y: 1 });
    f.tick(HOLD_MS);
    expect(hold.up()).toBe(true);
    // Once answered, the next press starts clean.
    expect(hold.up()).toBe(false);
  });

  it('a short tap is not a hold: lifting before the time leaves the page alone', () => {
    const f = fakeClock();
    const onHold = vi.fn();
    const hold = createHold(onHold, f.clock);
    hold.down({ x: 1, y: 1 });
    f.tick(200);
    expect(hold.up()).toBe(false);
    f.tick(1000);
    expect(onHold).not.toHaveBeenCalled();
  });

  it('moving after the sheet has opened does not cancel what it already did', () => {
    const f = fakeClock();
    const hold = createHold(() => {}, f.clock);
    hold.down({ x: 0, y: 0 });
    f.tick(HOLD_MS);
    hold.move({ x: 50, y: 50 });
    expect(hold.up()).toBe(true);
  });

  it('cancel stops a hold that is waiting', () => {
    const f = fakeClock();
    const onHold = vi.fn();
    const hold = createHold(onHold, f.clock);
    hold.down({ x: 0, y: 0 });
    hold.cancel();
    f.tick(1000);
    expect(onHold).not.toHaveBeenCalled();
  });

  it('a new press replaces a waiting one', () => {
    const f = fakeClock();
    const onHold = vi.fn();
    const hold = createHold(onHold, f.clock);
    hold.down({ x: 0, y: 0 });
    f.tick(300);
    hold.down({ x: 100, y: 100 });
    f.tick(300);
    expect(onHold).not.toHaveBeenCalled();
    f.tick(150);
    expect(onHold).toHaveBeenCalledWith({ x: 100, y: 100 });
  });
});

describe('the word in a sentence, in the textarea', () => {
  it('counts plain letters the same in both', () => {
    expect(wordRange('Petra counted the boats.', 14, 'boats')).toEqual({ start: 14, end: 19 });
  });

  it('an emoji before the word is one code point but two units in the textarea', () => {
    // "🕯 Mara lit the lanternto": the emoji is one code point and two UTF-16 units.
    const sentence = '🕯 Mara lit the lanternto before the rain.';
    const cps = Array.from(sentence);
    const codePointStart = cps.findIndex((_, i) => cps.slice(i).join('').startsWith('lanternto'));
    expect(codePointStart).toBe(15);
    const range = wordRange(sentence, codePointStart, 'lanternto');
    expect(sentence.slice(range.start, range.end)).toBe('lanternto');
    expect(range.start).toBe(16);
  });

  it('two emoji before the word are counted the same way', () => {
    const sentence = '🕯🌧 Ila kept the lanternto dry.';
    const cps = Array.from(sentence);
    const start = cps.findIndex((_, i) => cps.slice(i).join('').startsWith('lanternto'));
    const range = wordRange(sentence, start, 'lanternto');
    expect(sentence.slice(range.start, range.end)).toBe('lanternto');
  });
});
