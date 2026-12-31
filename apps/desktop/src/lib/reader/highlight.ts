const HIGHLIGHT = 'reader-hit';
const SAID = 'reader-said';
const GOING = 'reader-cut';

const HIGHLIGHTS = (): { set(name: string, h: unknown): void; delete(name: string): void } | null => {
  const css = (globalThis as unknown as { CSS?: { highlights?: { set(n: string, h: unknown): void; delete(n: string): void } } }).CSS;
  return css?.highlights ?? null;
};

function wrapInMarks(range: Range, name: string) {
  const doc = document;
  const walker = doc.createTreeWalker(range.commonAncestorContainer, NodeFilter.SHOW_TEXT);
  const nodes: Text[] = [];
  for (let n = walker.nextNode() as Text | null; n; n = walker.nextNode() as Text | null) {
    if (range.intersectsNode(n)) nodes.push(n);
  }
  for (const n of nodes) {
    let s = 0;
    let e = n.data.length;
    if (n === range.startContainer) s = range.startOffset;
    if (n === range.endContainer) e = range.endOffset;
    if (e <= s) continue;
    let mid = n;
    if (e < mid.data.length) mid.splitText(e);
    if (s > 0) mid = mid.splitText(s);
    const mark = doc.createElement('mark');
    mark.className = name;
    mid.parentNode?.insertBefore(mark, mid);
    mark.appendChild(mid);
  }
}

// Marks a search hit, or what is being read aloud, with the CSS Highlight API when the browser has it.
export function markHit(range: Range, said = false): void {
  const name = said ? SAID : HIGHLIGHT;
  const highlights = HIGHLIGHTS();
  const Ctor = (globalThis as unknown as { Highlight?: new (r: Range) => unknown }).Highlight;
  if (highlights && Ctor) highlights.set(name, new Ctor(range));
  else wrapInMarks(range, name);
}

// Draws a line through a text that is being deleted, until the chapter comes back without it. Returns what takes the
// line off again.
export function strikeText(range: Range): () => void {
  const Ctor = (globalThis as unknown as { Highlight?: new (r: Range) => unknown }).Highlight;
  if (Ctor) HIGHLIGHTS()?.set(GOING, new Ctor(range));
  return () => HIGHLIGHTS()?.delete(GOING);
}

// Takes the mark of a search hit off again.
export function clearHit(root: HTMLElement) {
  HIGHLIGHTS()?.delete(HIGHLIGHT);
  HIGHLIGHTS()?.delete(SAID);
  for (const m of Array.from(root.querySelectorAll(`mark.${HIGHLIGHT}, mark.${SAID}`))) {
    const parent = m.parentNode;
    if (!parent) continue;
    while (m.firstChild) parent.insertBefore(m.firstChild, m);
    parent.removeChild(m);
    parent.normalize();
  }
}
