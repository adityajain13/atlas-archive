// Page maths for the pages mode. Text runs in CSS columns: each column is one page, and a view is one or two pages
// side by side. Scroll width tells how many columns a chapter has, so the page count follows the real layout.

export const PHONE_PADDING = { narrow: 14, normal: 22, wide: 32 } as const;
const PC_LEAST_REM = { narrow: 44, normal: 38, wide: 32 } as const;
const PC_SHARE = { narrow: 0.8, normal: 0.52, wide: 0.36 } as const;
const PC_EDGE = 96;

// How wide the text is in a PC window: a share of the window, so that a large screen is used, and never so narrow that
// a small window loses its text. A spread has two of these side by side.
export function pcMeasure(margins: keyof typeof PC_SHARE, window: number, spread = false): number {
  const least = PC_LEAST_REM[margins] * 16;
  const want = spread ? Math.max(2 * least + SPREAD_GAP, window * Math.min(0.94, PC_SHARE[margins] * 1.4)) : Math.max(least, window * PC_SHARE[margins]);
  return Math.max(1, Math.floor(Math.min(want, window - PC_EDGE)));
}
export const SPREAD_GAP = 64;

export interface PageLayout {
  column: number; // width of one column
  gap: number; // space between columns
  step: number; // column plus gap: how far one column moves
  perView: number; // columns on screen at once
}

// pad is the side padding inside the box (phones). A spread has no padding and a wider gap in the middle.
export function pageLayout(width: number, pad: number, spread: boolean): PageLayout {
  if (spread) {
    const column = Math.floor((width - SPREAD_GAP) / 2);
    return { column, gap: SPREAD_GAP, step: column + SPREAD_GAP, perView: 2 };
  }
  const column = width - 2 * pad;
  return { column, gap: 2 * pad, step: column + 2 * pad, perView: 1 };
}

// Scroll width is pad + n columns + (n - 1) gaps + pad. Solving for n gives the column count.
export function columnCount(scrollWidth: number, layout: PageLayout, pad: number): number {
  return Math.max(1, Math.round((scrollWidth - 2 * pad + layout.gap) / layout.step));
}

export function viewCount(columns: number, perView: number): number {
  return Math.max(1, Math.ceil(columns / perView));
}

export function viewOfColumn(column: number, perView: number): number {
  return Math.floor(column / perView);
}

export function translateFor(view: number, layout: PageLayout): number {
  return -view * layout.perView * layout.step;
}

// Which column a screen x falls in, for the first column at boxLeft.
export function columnAtX(x: number, boxLeft: number, layout: PageLayout): number {
  return Math.max(0, Math.floor((x - boxLeft) / layout.step));
}

// The page a turn lands on. view -1 means the last view of the chapter, used when a turn goes back into a chapter
// whose page count is not known until it is laid out. Null at the start or the end of the fic.
export interface PagePlace {
  chapter: number;
  view: number;
}

export function turnPage(at: PagePlace, dir: 1 | -1, views: number, chapterCount: number): PagePlace | null {
  if (dir === 1) {
    if (at.view + 1 < views) return { chapter: at.chapter, view: at.view + 1 };
    if (at.chapter + 1 < chapterCount) return { chapter: at.chapter + 1, view: 0 };
    return null;
  }
  if (at.view > 0) return { chapter: at.chapter, view: at.view - 1 };
  if (at.chapter > 0) return { chapter: at.chapter - 1, view: -1 };
  return null;
}
