import { describe, expect, it } from 'vitest';
import { compareSpots, leftText, offsetsOf, percentOf, placeAtShare, shareAt, spotOnScreen } from './progress';

const o = offsetsOf([1000, 3000, 2000]);

describe('progress by words', () => {
  it('adds the words before the chapter and the part read in it', () => {
    expect(shareAt(o, 0, 0)).toBe(0);
    expect(shareAt(o, 1, 0.5)).toBeCloseTo(2500 / 6000, 6);
    expect(shareAt(o, 2, 1)).toBe(1);
  });

  it('never shows 100 percent unless the end was reached', () => {
    expect(percentOf(0.999, false)).toBe(99);
    expect(percentOf(0.999, true)).toBe(100);
    expect(percentOf(0.345, false)).toBe(34);
  });

  it('the slider goes to the chapter and fraction under a share', () => {
    expect(placeAtShare(o, 0.2)).toEqual({ chapter: 1, fraction: expect.any(Number) });
    const p = placeAtShare(o, 0.5);
    expect(p.chapter).toBe(1);
    expect(p.fraction).toBeCloseTo(2 / 3, 6);
  });

  it('says how long is left in the chapter at 240 words a minute', () => {
    expect(leftText(3000, 0)).toBe('about 13 min left in chapter');
    expect(leftText(3000, 1)).toBe('less than a minute left in chapter');
    expect(leftText(200, 0.5)).toBe('less than a minute left in chapter');
  });

  it('orders spots and tests the screen range', () => {
    const a = { chapter: 1, block: 4, char: 0, text: '' };
    const b = { chapter: 2, block: 0, char: 9, text: '' };
    expect(compareSpots(a, b)).toBeLessThan(0);
    expect(spotOnScreen({ chapter: 1, block: 9, char: 0, text: '' }, a, b)).toBe(true);
    expect(spotOnScreen({ chapter: 2, block: 1, char: 0, text: '' }, a, b)).toBe(false);
  });
});
