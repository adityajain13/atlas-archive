import { describe, expect, it, beforeEach } from 'vitest';
import { blocksInBox, charAtPoint, codePointCount, firstBlockAtY, rangeFor, selectedSpan, spotTextOf, type RectOf } from './spot';

// Blocks laid out one under the other, 30 px each, with a 10 px gap in one place for a chapter gap.
function mount(html: string): HTMLElement {
  const root = document.createElement('div');
  root.innerHTML = html;
  document.body.appendChild(root);
  return root;
}

const CHAPTERS = `
<section data-chapter="0">
  <p data-b="0">Opening line of the first chapter, with a comma.</p>
  <p data-b="1">Second block 🙂 with an emoji right in front of the end.</p>
  <blockquote data-b="2">Quoted words   spread   over spaces and a long tail of text.</blockquote>
</section>
<section data-chapter="1">
  <p data-b="0">The next chapter starts here.</p>
</section>`;

describe('spot maths', () => {
  let root: HTMLElement;
  beforeEach(() => {
    document.body.innerHTML = '';
    root = mount(CHAPTERS);
  });

  it('counts code points, so an emoji is one place', () => {
    expect(codePointCount('a🙂b')).toBe(3);
    expect(codePointCount('')).toBe(0);
  });

  it('collapses whitespace and cuts the spot text at 48 code points', () => {
    const block = root.querySelector('[data-chapter="0"] [data-b="2"]') as HTMLElement;
    expect(spotTextOf(block)).toBe('Quoted words spread over spaces and a long tail of text.'.slice(0, 48));
    const long = document.createElement('p');
    long.textContent = 'x'.repeat(60);
    expect(codePointCount(spotTextOf(long))).toBe(48);
  });

  it('finds the first block whose bottom is below the reading line, by halving', () => {
    const blocks = Array.from(root.querySelectorAll<HTMLElement>('[data-b]'));
    const rect: RectOf = (el) => {
      const i = blocks.indexOf(el as HTMLElement);
      return { top: i * 30, bottom: i * 30 + 30, left: 0, right: 400 };
    };
    expect(firstBlockAtY(blocks, 0, rect)).toBe(blocks[0]);
    expect(firstBlockAtY(blocks, 31, rect)).toBe(blocks[1]);
    expect(firstBlockAtY(blocks, 89, rect)).toBe(blocks[2]);
    expect(firstBlockAtY(blocks, 900, rect)).toBe(blocks[3]);
  });

  it('gives the blocks that touch a box, first and last, in order', () => {
    const blocks = Array.from(root.querySelectorAll<HTMLElement>('[data-b]'));
    const rect: RectOf = (el) => {
      const i = blocks.indexOf(el as HTMLElement);
      return { top: 0, bottom: 100, left: i * 200, right: i * 200 + 200 };
    };
    const hit = blocksInBox(blocks, { top: 0, bottom: 100, left: 210, right: 590 }, rect);
    expect(hit?.first).toBe(blocks[1]);
    expect(hit?.last).toBe(blocks[2]);
    expect(blocksInBox(blocks, { top: 0, bottom: 100, left: 5000, right: 5100 }, rect)).toBeNull();
  });

  it('without a caret lookup (jsdom) the char is 0', () => {
    const block = root.querySelector('[data-chapter="0"] [data-b="0"]') as HTMLElement;
    expect(charAtPoint(block, 3, 3)).toBe(0);
  });

  it('a range for a spot counts code points, so an emoji before the spot is one step', () => {
    // Block 1 is "Second block 🙂 with ...": 14 code points before the space that follows the emoji.
    const r = rangeFor(root, { chapter: 0, block: 1, char: 14, text: '' }, 0);
    expect(r).not.toBeNull();
    expect(r!.startContainer.textContent!.slice(r!.startOffset, r!.startOffset + 1)).toBe(' ');
    expect(r!.startContainer.textContent!.slice(0, r!.startOffset)).toBe('Second block 🙂');
  });

  it('a range with a length covers that many code points', () => {
    // Block 0 starts "Opening line": char 7 is the space after "Opening".
    const r = rangeFor(root, { chapter: 0, block: 0, char: 7, text: '' }, 5);
    expect(r!.toString()).toBe(' line');
  });

  it('a spot past the end of its block lands at the end of the text', () => {
    const r = rangeFor(root, { chapter: 1, block: 0, char: 999, text: '' });
    expect(r!.startContainer.textContent!.length).toBe(r!.startOffset);
  });

  it('returns null for a block that is not mounted', () => {
    expect(rangeFor(root, { chapter: 5, block: 0, char: 0, text: '' })).toBeNull();
  });

  it('a selection becomes a place in code points, without the empty start of the next paragraph', () => {
    const block = (c: number, b: number) => root.querySelector(`[data-chapter="${c}"] [data-b="${b}"]`) as HTMLElement;
    const r = document.createRange();
    r.setStart(block(0, 0).firstChild as Text, 8);
    r.setEnd(block(0, 1), 0);
    const one = selectedSpan(root, r);
    const text = block(0, 0).textContent as string;
    expect(one).toEqual({ span: { chapter: 0, block: 0, char: 8, end_block: 0, end_char: Array.from(text).length }, text: text.slice(8).trim() });
    r.setEnd(block(1, 0), 1);
    expect(selectedSpan(root, r)).toBe('chapters');
    r.collapse(true);
    expect(selectedSpan(root, r)).toBeNull();
  });
});
