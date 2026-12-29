import { describe, expect, it } from 'vitest';
import { columnAtX, columnCount, pageLayout, pcMeasure, translateFor, turnPage, viewCount, viewOfColumn } from './pages';

describe('page layout', () => {
  it('one page per view on a phone, with the side padding as the gap', () => {
    const l = pageLayout(412, 22, false);
    expect(l).toEqual({ column: 368, gap: 44, step: 412, perView: 1 });
  });

  it('counts columns from scroll width, so a chapter of 5 and a half pages gives 6 views', () => {
    const l = pageLayout(412, 22, false);
    // Padding in, five pages, a half page, then the padding out: the scroll width is the columns times the step.
    const scrollWidth = 6 * l.step;
    expect(columnCount(scrollWidth, l, 22)).toBe(6);
    expect(viewCount(6, l.perView)).toBe(6);
  });

  it('a spread puts two columns in a view and keeps the middle gap', () => {
    const l = pageLayout(1200, 0, true);
    expect(l.perView).toBe(2);
    expect(l.column * 2 + l.gap).toBe(1200);
    const columns = 5;
    const scrollWidth = columns * l.step - l.gap;
    expect(columnCount(scrollWidth, l, 0)).toBe(5);
    expect(viewCount(columns, 2)).toBe(3);
    expect(viewOfColumn(4, 2)).toBe(2);
  });

  it('moves the content by whole views', () => {
    const l = pageLayout(412, 22, false);
    expect(translateFor(3, l)).toBe(-3 * 412);
    const s = pageLayout(1200, 0, true);
    expect(translateFor(1, s)).toBe(-2 * s.step);
  });

  it('finds the column under a screen x', () => {
    const l = pageLayout(412, 22, false);
    expect(columnAtX(0, 0, l)).toBe(0);
    expect(columnAtX(415, 0, l)).toBe(1);
    expect(columnAtX(-5, 0, l)).toBe(0);
  });
});

describe('turning pages', () => {
  it('turns inside a chapter, then into the next chapter at its first view', () => {
    expect(turnPage({ chapter: 0, view: 0 }, 1, 3, 5)).toEqual({ chapter: 0, view: 1 });
    expect(turnPage({ chapter: 0, view: 2 }, 1, 3, 5)).toEqual({ chapter: 1, view: 0 });
  });

  it('turns back into the previous chapter at its last view', () => {
    expect(turnPage({ chapter: 1, view: 0 }, -1, 3, 5)).toEqual({ chapter: 0, view: -1 });
    expect(turnPage({ chapter: 1, view: 2 }, -1, 3, 5)).toEqual({ chapter: 1, view: 1 });
  });

  it('stops at the ends of the fic', () => {
    expect(turnPage({ chapter: 0, view: 0 }, -1, 3, 5)).toBeNull();
    expect(turnPage({ chapter: 4, view: 2 }, 1, 3, 5)).toBeNull();
  });

  it('last page of chapter one, then next, is the first page of chapter two, and back again', () => {
    const last = { chapter: 0, view: 3 };
    const next = turnPage(last, 1, 4, 3);
    expect(next).toEqual({ chapter: 1, view: 0 });
    expect(turnPage(next!, -1, 4, 3)).toEqual({ chapter: 0, view: -1 });
  });
});

describe('the width of the text in a PC window', () => {
  it('uses a large screen, keeps a small one readable, and never runs over the edge', () => {
    for (const w of [900, 1280, 1920, 2560]) {
      const [narrow, normal, wide] = [pcMeasure('narrow', w), pcMeasure('normal', w), pcMeasure('wide', w)];
      expect(narrow).toBeGreaterThan(normal);
      expect(normal).toBeGreaterThan(wide);
      expect(narrow).toBeLessThanOrEqual(w - 96);
      expect(pcMeasure('narrow', w, true)).toBeLessThanOrEqual(w - 96);
    }
    expect(pcMeasure('narrow', 2560)).toBe(2048);
    expect(pcMeasure('wide', 900)).toBe(512);
  });
});
