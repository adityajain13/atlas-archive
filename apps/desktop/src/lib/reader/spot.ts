// Places in the text. A spot is a block number and a count of code points into the block, the same as Rust counts
// them. Layout is measured through a rect provider so the maths can be tested without a browser.
import type { Spot, TextSpan } from '../../api/types';

export interface Rect {
  top: number;
  bottom: number;
  left: number;
  right: number;
}
export type RectOf = (el: Element) => Rect;

export const boxRect: RectOf = (el) => {
  const r = el.getBoundingClientRect();
  return { top: r.top, bottom: r.bottom, left: r.left, right: r.right };
};

// Matches the Rust side: the text is cut at 48 code points after whitespace is collapsed.
const SPOT_TEXT_LENGTH = 48;

export function codePointCount(s: string): number {
  let n = 0;
  for (const _ of s) n += 1;
  return n;
}

export function spotTextOf(block: Element): string {
  const collapsed = (block.textContent ?? '').replace(/\s+/g, ' ').trimStart();
  return Array.from(collapsed).slice(0, SPOT_TEXT_LENGTH).join('');
}

export function blocksIn(root: ParentNode): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>('[data-b]'));
}

export function chapterOf(block: Element): number {
  const section = block.closest('[data-chapter]');
  return section ? Number((section as HTMLElement).dataset.chapter) : -1;
}

export function findBlock(root: ParentNode, chapter: number, block: number): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-chapter="${chapter}"] [data-b="${block}"]`);
}

// Blocks are in document order and their bottoms only grow, so the first block whose bottom is below y is found by
// halving. Used for the scroll mode only; columns break this order.
export function firstBlockAtY(blocks: HTMLElement[], y: number, rectOf: RectOf = boxRect): HTMLElement | null {
  let lo = 0;
  let hi = blocks.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (rectOf(blocks[mid]).bottom > y) hi = mid;
    else lo = mid + 1;
  }
  return blocks[lo] ?? blocks[blocks.length - 1] ?? null;
}

export interface Box {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

// The first and last block with any part inside the box, in document order.
export function blocksInBox(blocks: HTMLElement[], box: Box, rectOf: RectOf = boxRect): { first: HTMLElement; last: HTMLElement } | null {
  let first: HTMLElement | null = null;
  let last: HTMLElement | null = null;
  for (const el of blocks) {
    const r = rectOf(el);
    if (r.right <= box.left || r.left >= box.right || r.bottom <= box.top || r.top >= box.bottom) continue;
    if (!first) first = el;
    last = el;
  }
  return first && last ? { first, last } : null;
}

// Code points from the start of the block to a point in the DOM.
export function codePointsBefore(block: Element, node: Node, offset: number): number {
  const range = block.ownerDocument.createRange();
  range.setStart(block, 0);
  range.setEnd(node, offset);
  return codePointCount(range.toString());
}

// The text selected in the chapters under `root`. Null when nothing there is selected, and 'chapters' when it goes over
// the end of one, as a deletion stays in its chapter.
export function selectedSpan(root: Element, range: Range): { span: TextSpan; text: string } | 'chapters' | null {
  if (range.collapsed) return null;
  const blocks = blocksIn(root).filter((b) => range.intersectsNode(b));
  const parts = blocks
    .map((b) => {
      const from = b.contains(range.startContainer) ? codePointsBefore(b, range.startContainer, range.startOffset) : 0;
      const to = b.contains(range.endContainer) ? codePointsBefore(b, range.endContainer, range.endOffset) : codePointCount(b.textContent ?? '');
      return { b, from, to, text: Array.from(b.textContent ?? '').slice(from, to).join('') };
    })
    // A selection often ends at the very start of the next paragraph, with none of it.
    .filter((p) => p.text.trim() !== '');
  if (parts.length === 0) return null;
  const [first, last] = [parts[0], parts[parts.length - 1]];
  const chapter = chapterOf(first.b);
  if (chapter < 0) return null;
  if (chapterOf(last.b) !== chapter) return 'chapters';
  return {
    span: { chapter, block: Number(first.b.dataset.b), char: first.from, end_block: Number(last.b.dataset.b), end_char: last.to },
    text: parts.map((p) => p.text.trim()).join('\n'),
  };
}

// The code point under a screen point inside the block. Falls back to the start where the browser has no caret
// lookup (jsdom) or the point is not on the text.
export function charAtPoint(block: Element, x: number, y: number): number {
  const doc = block.ownerDocument as Document & {
    caretPositionFromPoint?: (x: number, y: number) => { offsetNode: Node; offset: number } | null;
    caretRangeFromPoint?: (x: number, y: number) => { startContainer: Node; startOffset: number } | null;
  };
  let node: Node | null = null;
  let offset = 0;
  if (doc.caretPositionFromPoint) {
    const p = doc.caretPositionFromPoint(x, y);
    if (p) {
      node = p.offsetNode;
      offset = p.offset;
    }
  } else if (doc.caretRangeFromPoint) {
    const r = doc.caretRangeFromPoint(x, y);
    if (r) {
      node = r.startContainer;
      offset = r.startOffset;
    }
  }
  if (!node || !block.contains(node)) return 0;
  return codePointsBefore(block, node, offset);
}

export function spotFor(block: HTMLElement, x: number, y: number): Spot {
  const chapter = chapterOf(block);
  return {
    chapter,
    block: Number(block.dataset.b),
    char: charAtPoint(block, x, y),
    text: spotTextOf(block),
  };
}

// The spot at the reading line of a scrolling page. x is the left edge of the text, so the caret lands at the start of
// the line that crosses the line.
export function spotAtLine(blocks: HTMLElement[], readY: number, rectOf: RectOf = boxRect): Spot | null {
  const el = firstBlockAtY(blocks, readY, rectOf);
  if (!el) return null;
  return spotFor(el, rectOf(el).left + 2, readY);
}

// The spot at the top left of one page (column view).
export function spotAtBox(block: HTMLElement | null, box: Box): Spot | null {
  if (!block) return null;
  return spotFor(block, box.left + 2, box.top + 2);
}

// A range over a spot, or over `length` code points after it. The end is clamped to the block's text.
export function rangeInBlock(block: Element, char: number, length = 0): Range | null {
  const doc = block.ownerDocument;
  const walker = doc.createTreeWalker(block, NodeFilter.SHOW_TEXT);
  const end = char + length;
  let seen = 0;
  let start: { node: Text; offset: number } | null = null;
  let stop: { node: Text; offset: number } | null = null;
  let last: Text | null = null;
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    last = node;
    const cps = Array.from(node.data);
    const len = cps.length;
    if (!start && char <= seen + len) start = { node, offset: utf16Offset(cps, char - seen) };
    if (start && length > 0 && end <= seen + len) {
      stop = { node, offset: utf16Offset(cps, end - seen) };
      break;
    }
    seen += len;
  }
  const range = doc.createRange();
  if (!start) {
    if (!last) {
      range.setStart(block, 0);
      range.collapse(true);
      return range;
    }
    start = { node: last, offset: last.data.length };
  }
  range.setStart(start.node, start.offset);
  if (stop) range.setEnd(stop.node, stop.offset);
  else if (length > 0 && last) range.setEnd(last, last.data.length);
  else range.collapse(true);
  return range;
}

function utf16Offset(cps: string[], count: number): number {
  let n = 0;
  for (let i = 0; i < count && i < cps.length; i += 1) n += cps[i].length;
  return n;
}

// Where a spot is in the root, or null when its block is not mounted.
export function rangeFor(root: ParentNode, spot: Spot, length = 0): Range | null {
  const block = findBlock(root, spot.chapter, spot.block);
  return block ? rangeInBlock(block, spot.char, length) : null;
}

export function sameBlock(a: Spot, b: Spot): boolean {
  return a.chapter === b.chapter && a.block === b.block;
}
