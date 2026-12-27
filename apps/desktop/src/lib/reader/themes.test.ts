import { describe, expect, it } from 'vitest';
import { contrast, THEMES } from './themes';

describe('reading themes', () => {
  it('has the four themes in order', () => {
    expect(THEMES.map((t) => t.name)).toEqual(['Black', 'Dark grey', 'Sepia', 'White']);
  });

  for (const t of THEMES) {
    it(`${t.name}: text is at least 7:1 and muted text at least 4.5:1, also on the raised bars`, () => {
      expect(contrast(t.text, t.bg)).toBeGreaterThanOrEqual(7);
      expect(contrast(t.muted, t.bg)).toBeGreaterThanOrEqual(4.5);
      expect(contrast(t.text, t.raised)).toBeGreaterThanOrEqual(7);
      expect(contrast(t.muted, t.raised)).toBeGreaterThanOrEqual(4.5);
    });

    it(`${t.name}: links and focus rings stand out at least 3:1 from the page`, () => {
      expect(contrast(t.link, t.bg)).toBeGreaterThanOrEqual(3);
    });
  }

  it('the contrast ratio is symmetric and 21 for black on white', () => {
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 1);
    expect(contrast('#ffffff', '#000000')).toBeCloseTo(21, 1);
  });
});
