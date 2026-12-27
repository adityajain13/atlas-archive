import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createSaver, placeKey, SAVE_AFTER_MS, SAVE_EVERY_MS, type Place } from './saver';

const at = (block: number, char = 0, atEnd = false): Place => ({ spot: { chapter: 0, block, char, text: 'x' }, atEnd });

describe('saver timing', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(10_000);
  });
  afterEach(() => vi.useRealTimers());

  it('saves nothing before the first restore finishes', () => {
    const save = vi.fn();
    const s = createSaver(save);
    s.moved(at(1));
    vi.advanceTimersByTime(5000);
    s.flush();
    expect(save).not.toHaveBeenCalled();
  });

  it('saves at once on the first move after a restore, then 400 ms after it stops', () => {
    const save = vi.fn();
    const s = createSaver(save);
    s.restored(at(0));
    s.moved(at(1));
    expect(save).toHaveBeenCalledTimes(1);
    s.moved(at(2));
    s.moved(at(3));
    vi.advanceTimersByTime(SAVE_AFTER_MS - 1);
    expect(save).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(1);
    expect(save).toHaveBeenCalledTimes(2);
    expect(save.mock.calls[1][0].spot.block).toBe(3);
  });

  it('never saves more often than every 2 s while the person keeps moving', () => {
    const save = vi.fn();
    const s = createSaver(save);
    s.restored(at(0));
    for (let t = 0; t < 10_000; t += 100) {
      s.moved(at(1 + t / 100));
      vi.advanceTimersByTime(100);
    }
    // One save at the start, then one each 2 s, the last 400 ms after the moves stop.
    const times = save.mock.calls.length;
    expect(times).toBeGreaterThanOrEqual(5);
    expect(times).toBeLessThanOrEqual(7);
    s.stop();
  });

  it('does not save when the place did not change', () => {
    const save = vi.fn();
    const s = createSaver(save);
    s.restored(at(4, 10));
    s.moved(at(4, 10));
    vi.advanceTimersByTime(SAVE_AFTER_MS * 3);
    s.flush();
    expect(save).not.toHaveBeenCalled();
  });

  it('saves the end once, even when the place is the same, because the end is a new fact', () => {
    const save = vi.fn();
    const s = createSaver(save);
    s.restored(at(4, 10));
    s.moved(at(4, 10, true));
    vi.advanceTimersByTime(SAVE_EVERY_MS);
    expect(save).toHaveBeenCalledTimes(1);
    expect(save.mock.calls[0][0].atEnd).toBe(true);
  });

  it('flush saves at once when leaving', () => {
    const save = vi.fn();
    const s = createSaver(save);
    s.restored(null);
    s.moved(at(2));
    vi.advanceTimersByTime(1000);
    s.moved(at(7));
    s.flush();
    expect(save).toHaveBeenCalledTimes(2);
    expect(save.mock.calls[1][0].spot.block).toBe(7);
    vi.advanceTimersByTime(SAVE_EVERY_MS * 2);
    expect(save).toHaveBeenCalledTimes(2);
  });

  it('keys differ by chapter, block, char and end', () => {
    expect(placeKey(at(1, 2))).not.toBe(placeKey(at(1, 3)));
    expect(placeKey(at(1, 2))).not.toBe(placeKey(at(1, 2, true)));
  });
});
