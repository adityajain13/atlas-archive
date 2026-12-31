// The text of one fic on screen. Scroll mode keeps a window of chapters around the reading line. Pages mode lays the
// current chapter out in CSS columns and moves it by whole views. Both keep the spot through layout changes: the
// block at the reading line is an anchor, and its place is put back after anything above it moves.
import { startsWithTitle } from '../../lib/reader/title';
import { forwardRef, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type MouseEvent as RMouseEvent, type PointerEvent as RPointerEvent, type ReactNode, type WheelEvent as RWheelEvent } from 'react';
import { api } from '../../api';
import type { ReaderChapter, Spot, TextSpan } from '../../api/types';
import { columnCount, pageLayout, pcMeasure, PHONE_PADDING, SPREAD_GAP, translateFor, turnPage, viewCount, viewOfColumn, type PageLayout } from '../../lib/reader/pages';
import { type Place } from '../../lib/reader/saver';
import { blocksIn, blocksInBox, boxRect, findBlock, firstBlockAtY, rangeInBlock, selectedSpan, spotFor, type Box } from '../../lib/reader/spot';
import { LINE_SPACING, type ReaderSettings } from '../../lib/reader/settings';
import { createHold, type Hold } from '../../lib/reader/hold';

// The reading line is this far below the top of the screen in scroll mode.
const READ_LINE = 16;
// How long a turned page takes to slide in.
const SLIDE_MS = 260;
// The top and bottom room of a page.
const PAGE_PAD_Y = 16;
// Chapter text kept in memory at most.
const CACHE_MAX = 7;
const HIGHLIGHT = 'reader-hit';

export interface Move {
  place: Place;
  fraction: number; // how far through the chapter the reading line is, 0 to 1
  first: Spot; // first and last block on screen
  last: Spot;
  user: boolean; // the person moved it (a scroll, a turn, a tap)
  restore: boolean; // the place was put back after a change of layout or a jump
  page: { view: number; views: number } | null; // pages mode: the view on screen and how many there are
}

export interface Hit {
  spot: Spot;
  len: number;
}

export interface SurfaceHandle {
  turn(dir: 1 | -1): void; // a page, or a screen in scroll mode
  step(dir: 1 | -1): void; // an arrow key: a page in pages mode, a short scroll in scroll mode
  // `middle` puts the line in the middle of the screen when scrolling, for a search hit. Else it goes to the reading line.
  goTo(spot: Spot, middle?: boolean): void;
  goChapter(chapter: number, where: 'start' | 'end'): void;
  // A place part way through a chapter, for the slider. The block is worked out from the chapter's text.
  goFraction(chapter: number, fraction: number): void;
  // Loads the chapters on screen again (after a change to the text) and keeps the reading place.
  reload(): Promise<void>;
}

export interface SurfaceProps {
  bookId: number;
  chapters: ReaderChapter[];
  settings: ReaderSettings;
  wide: boolean;
  spreadOn: boolean;
  safeTop?: number;
  fontFamily: string;
  start: Spot | null;
  hit: Hit | null;
  endNote: ReactNode;
  onMove(m: Move): void;
  onTap(zone: 'any' | 'left' | 'right' | 'middle'): void;
  onNotice(text: string): void;
  // A word held (touch) or right-clicked or double-clicked (mouse): the place of that word.
  onHold(spot: Spot): void;
  // A right click on selected text (mouse only): what is selected, and where the click was.
  onSelected?(picked: Selected): void;
}

export interface Selected {
  span: TextSpan;
  text: string;
  range: Range;
  x: number;
  y: number;
}

interface Snap {
  spot: Spot;
  first: Spot;
  last: Spot;
  fraction: number;
  atEnd: boolean;
}

interface Geo {
  pad: number;
  contentW: number;
  offsetLeft: number;
  colH: number;
  layout: PageLayout;
}

function around(c: number, n: number): { from: number; to: number } {
  return { from: Math.max(0, c - 1), to: Math.min(n - 1, c + 1) };
}

// Chapters kept in the window: the ones around the reading line, at most three away.
function keepWindow(r: { from: number; to: number }, c: number, n: number): { from: number; to: number } {
  const from = Math.max(Math.min(r.from, c - 1), c - 3, 0);
  const to = Math.min(Math.max(r.to, c + 1), c + 3, n - 1);
  return from === r.from && to === r.to ? r : { from, to };
}

// Where a saved place is on the screen: the letter itself. An empty range at a line break is measured at the end of the
// line before, which can be on the page before.
function placeRect(block: HTMLElement, char: number): DOMRect {
  const rects = rangeInBlock(block, char, 1)?.getClientRects();
  return rects?.[rects.length - 1] ?? block.getBoundingClientRect();
}

// How much of a chapter has gone by, 0 to 1: 0 with its first line in view at the top, and 1 as soon as its
// last line is on the screen.
function scrolledPart(section: Element, top: number, bottom: number): number {
  const b = section.getBoundingClientRect();
  const more = b.height - (bottom - top);
  if (more <= 0) return b.bottom <= bottom + 2 ? 1 : 0;
  return Math.max(0, Math.min(1, (top - b.top) / more));
}

function listOf(r: { from: number; to: number }): number[] {
  const out: number[] = [];
  for (let c = r.from; c <= r.to; c += 1) out.push(c);
  return out;
}

const HIGHLIGHTS = (): { set(name: string, h: unknown): void; delete(name: string): void } | null => {
  const css = (globalThis as unknown as { CSS?: { highlights?: { set(n: string, h: unknown): void; delete(n: string): void } } }).CSS;
  return css?.highlights ?? null;
};

// A chapter's text. Lines made only of asterisks become centred breaks; the text itself is the cleaner's.
function ChapterText({ html }: { html: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    for (const b of Array.from(el.querySelectorAll<HTMLElement>('[data-b]'))) {
      if (/^\s*(\*\s*){3,}$/.test(b.textContent ?? '')) b.classList.add('break');
    }
  }, [html]);
  return <div ref={ref} className="reader-text" dangerouslySetInnerHTML={{ __html: html }} />;
}

function wrapInMarks(range: Range) {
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
    mark.className = HIGHLIGHT;
    mid.parentNode?.insertBefore(mark, mid);
    mark.appendChild(mid);
  }
}

const GOING = 'reader-cut';
// Draws a line through a text that is being deleted, until the chapter comes back without it. Returns what takes the
// line off again.
export function strikeText(range: Range): () => void {
  const Ctor = (globalThis as unknown as { Highlight?: new (r: Range) => unknown }).Highlight;
  if (Ctor) HIGHLIGHTS()?.set(GOING, new Ctor(range));
  return () => HIGHLIGHTS()?.delete(GOING);
}

function clearHighlight(root: HTMLElement) {
  HIGHLIGHTS()?.delete(HIGHLIGHT);
  for (const m of Array.from(root.querySelectorAll('mark.' + HIGHLIGHT))) {
    const parent = m.parentNode;
    if (!parent) continue;
    while (m.firstChild) parent.insertBefore(m.firstChild, m);
    parent.removeChild(m);
    parent.normalize();
  }
}

export const Surface = forwardRef<SurfaceHandle, SurfaceProps>(function Surface(props, ref) {
  const { bookId, chapters, settings, wide, spreadOn, safeTop = 0, fontFamily, start, hit, endNote, onMove, onTap, onNotice, onHold, onSelected } = props;
  const n = chapters.length;
  const pages = settings.mode === 'pages';
  const settingsKey = JSON.stringify(settings);

  const onMoveRef = useRef(onMove);
  const onTapRef = useRef(onTap);
  const onNoticeRef = useRef(onNotice);
  const onHoldRef = useRef(onHold);
  onMoveRef.current = onMove;
  onTapRef.current = onTap;
  onNoticeRef.current = onNotice;
  onHoldRef.current = onHold;

  const wrapRef = useRef<HTMLDivElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<HTMLDivElement>(null);
  const colRef = useRef<HTMLDivElement>(null);

  const [html, setHtml] = useState<Record<number, string>>({});
  const [failed, setFailed] = useState<Record<number, boolean>>({});
  const [range, setRange] = useState(() => around(start?.chapter ?? 0, n));
  const [cur, setCur] = useState(start?.chapter ?? 0);
  const [pageAt, setPageAt] = useState<{ chapter: number; view: number }>({ chapter: start?.chapter ?? 0, view: 0 });
  const [views, setViews] = useState(1);
  const [box, setBox] = useState({ w: 0, h: 0 });
  const [drag, setDrag] = useState(0);
  const [animate, setAnimate] = useState(false);
  const [tick, setTick] = useState(0);
  const [restoreTick, setRestoreTick] = useState(0);

  const htmlRef = useRef(html);
  htmlRef.current = html;
  const failedRef = useRef(failed);
  failedRef.current = failed;
  const curRef = useRef(cur);
  curRef.current = cur;
  const pageAtRef = useRef(pageAt);
  pageAtRef.current = pageAt;
  const wantedRef = useRef<number[]>([]);
  const inflight = useRef(new Set<number>());

  const pendingRestore = useRef<(Spot & { fraction?: number; middle?: boolean }) | null>(start);
  // Pages mode: a restore is reported once the view it landed on is on screen.
  const restoreTarget = useRef<{ chapter: number; view: number } | null>(null);
  const lastSpot = useRef<Spot | null>(start);
  const anchor = useRef<{ el: Element; top: number } | null>(null);
  const ignoreScrollUntil = useRef(0);
  const userTurn = useRef(false);
  // A jump the person asked for (a search hit, a contents line, the slider) is a move, so it is saved.
  const userJump = useRef(false);
  const suppressClick = useRef(false);
  const gesture = useRef<{ x: number; y: number; t: number; touch: boolean; moved: number } | null>(null);
  const wheelLock = useRef(0);
  const rafRef = useRef(0);
  // The word held: the hold is found from the element under the press, and opens the sheet when it has been held still.
  const holdEl = useRef<Element | null>(null);
  const holdPoint = useRef({ x: 0, y: 0 });
  const holdRef = useRef<Hold | null>(null);
  if (holdRef.current === null) {
    holdRef.current = createHold(() => {
      const el = holdEl.current;
      if (el) openFixAt(el, holdPoint.current);
    });
  }

  // The space beside the phone's camera. Scrolled text runs through it; a page and the reading line start below it.
  const safeRef = useRef(safeTop);
  safeRef.current = safeTop;

  // The phone tells the height of the strip a moment after the fic opens. A fic at its very start stays there.
  const atTop = useRef(true);
  useLayoutEffect(() => {
    if (!atTop.current || !scrollRef.current) return;
    scrollRef.current.scrollTop = 0;
    recordAnchor();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [safeTop]);

  // Layout numbers. A phone uses the padding; a PC window has a measure in ems, and a spread has two columns.
  const geo: Geo = useMemo(() => {
    const colH = Math.max(0, box.h - 2 * PAGE_PAD_Y - safeTop);
    if (!wide) {
      const w = Math.floor(box.w);
      const pad = PHONE_PADDING[settings.margins];
      return { pad, contentW: w, offsetLeft: 0, colH, layout: pageLayout(w, pad, false) };
    }
    const spread = spreadOn;
    const contentW = pcMeasure(settings.margins, box.w, spread);
    return { pad: 0, contentW, offsetLeft: Math.max(0, Math.floor((box.w - contentW) / 2)), colH, layout: pageLayout(Math.max(1, contentW), 0, spread) };
  }, [box.w, box.h, wide, spreadOn, settings.margins, safeTop]);
  const geoRef = useRef(geo);
  geoRef.current = geo;
  const geoKey = `${geo.contentW}|${geo.offsetLeft}|${geo.colH}|${geo.pad}|${geo.layout.step}|${geo.layout.perView}`;

  const fractionIn = (container: Element, el: Element): number => {
    const all = blocksIn(container);
    const at = all.indexOf(el as HTMLElement);
    return all.length && at >= 0 ? at / all.length : 0;
  };

  // Where the reading line is now, from the DOM.
  const snapshot = useCallback((): Snap | null => {
    if (!pages) {
      const sc = scrollRef.current;
      if (!sc) return null;
      const blocks = blocksIn(sc);
      const r = sc.getBoundingClientRect();
      const line = r.top + safeRef.current + READ_LINE;
      const el = firstBlockAtY(blocks, line);
      if (!el) return null;
      const spot = spotFor(el, boxRect(el).left + 2, line);
      const firstEl = firstBlockAtY(blocks, r.top + safeRef.current) ?? el;
      const lastEl = firstBlockAtY(blocks, r.bottom - READ_LINE) ?? el;
      const section = el.closest('[data-chapter]');
      return {
        spot,
        first: spotFor(firstEl, boxRect(firstEl).left + 2, r.top + safeRef.current),
        last: spotFor(lastEl, boxRect(lastEl).left + 2, r.bottom - READ_LINE),
        fraction: section ? scrolledPart(section, r.top + safeRef.current, r.bottom) : 0,
        // Done once the last line of the story is on the screen. The space and the end note under it do not count.
        atEnd: spot.chapter === n - 1 && !!section && section.getBoundingClientRect().bottom <= r.bottom + 2 && htmlRef.current[n - 1] !== undefined,
      };
    }
    const v = viewRef.current;
    const col = colRef.current;
    if (!v || !col) return null;
    const g = geoRef.current;
    const vr = v.getBoundingClientRect();
    const b: Box = {
      top: vr.top + PAGE_PAD_Y + safeRef.current,
      bottom: vr.bottom - PAGE_PAD_Y,
      left: vr.left + g.offsetLeft + g.pad,
      right: vr.left + g.offsetLeft + g.contentW - g.pad,
    };
    const blocks = blocksIn(col);
    const hitBlocks = blocksInBox(blocks, b);
    const at = pageAtRef.current;
    const lastOfChapter = blocks[blocks.length - 1];
    if (!hitBlocks) {
      if (!lastOfChapter) return null;
      const spot = { chapter: at.chapter, block: Number(lastOfChapter.dataset.b), char: 0, text: '' };
      return { spot, first: spot, last: spot, fraction: 1, atEnd: at.chapter === n - 1 };
    }
    const spot = spotFor(hitBlocks.first, b.left + 2, b.top + 2);
    const last = spotFor(hitBlocks.last, b.left + 2, b.top + 2);
    const shownView = at.view < 0 ? Math.max(0, views - 1) : at.view;
    return {
      spot,
      first: spot,
      last,
      fraction: fractionIn(col, hitBlocks.first),
      // The end note may stand on a page of its own; the story is done before that.
      atEnd: at.chapter === n - 1 && (shownView >= views - 1 || hitBlocks.last === blocksIn(col).slice(-1)[0]),
    };
  }, [pages, n, views]);

  const emit = useCallback(
    (user: boolean, restore: boolean) => {
      const s = snapshot();
      if (!s) return;
      // A new layout starts the page a little before the place it was put back to. That place stays the one to go back to,
      // or every change of size (the keyboard, a turned phone) would slip a page towards the start.
      const kept = lastSpot.current;
      const onPage =
        !user && pages && kept && kept.chapter === s.first.chapter && kept.chapter === s.last.chapter &&
        (kept.block > s.first.block || (kept.block === s.first.block && kept.char >= s.first.char)) &&
        kept.block <= s.last.block;
      if (!onPage) lastSpot.current = s.spot;
      const at = pageAtRef.current;
      const page = pages ? { view: at.view < 0 ? Math.max(0, views - 1) : at.view, views } : null;
      onMoveRef.current({ place: { spot: s.spot, atEnd: s.atEnd }, fraction: s.fraction, first: s.first, last: s.last, user, restore, page });
    },
    [snapshot, pages, views],
  );

  // A change of the chapter window moves the page by itself, and the browser may report that as a scroll. Those
  // scroll events are not the person's, so they are not reported as moves.
  useLayoutEffect(() => {
    ignoreScrollUntil.current = Date.now() + 150;
  }, [range.from, range.to, pages]);

  // Keeps the block at the reading line where it was, after anything above it changed size.
  const recordAnchor = () => {
    const sc = scrollRef.current;
    if (!sc) return;
    const r = sc.getBoundingClientRect();
    const el = firstBlockAtY(blocksIn(sc), r.top + safeRef.current + READ_LINE);
    anchor.current = el ? { el, top: el.getBoundingClientRect().top } : null;
  };

  const correctAnchor = () => {
    const sc = scrollRef.current;
    if (!sc) return;
    const a = anchor.current;
    if (!a || !a.el.isConnected) {
      recordAnchor();
      return;
    }
    const d = a.el.getBoundingClientRect().top - a.top;
    if (Math.abs(d) >= 0.5) {
      ignoreScrollUntil.current = Date.now() + 150;
      sc.scrollTop += d;
    }
  };

  // Chapter text: fetched for the window (or the pages around the current chapter), kept at most CACHE_MAX.
  const wanted = pages ? [pageAt.chapter - 1, pageAt.chapter, pageAt.chapter + 1] : listOf(range);
  wantedRef.current = wanted;
  const load = (c: number) => {
    if (c < 0 || c >= n) return;
    if (htmlRef.current[c] !== undefined || inflight.current.has(c) || failedRef.current[c]) return;
    inflight.current.add(c);
    api
      .readerChapter(bookId, c)
      .then((text) => {
        setHtml((prev) => {
          const next = { ...prev, [c]: text };
          const keep = new Set([...wantedRef.current, curRef.current - 1, curRef.current, curRef.current + 1]);
          const keys = Object.keys(next).map(Number);
          if (keys.length > CACHE_MAX) {
            for (const k of keys) if (!keep.has(k) && Object.keys(next).length > CACHE_MAX) delete next[k];
          }
          return next;
        });
      })
      .catch(() => setFailed((f) => ({ ...f, [c]: true })))
      .finally(() => inflight.current.delete(c));
  };
  useEffect(() => {
    for (const c of wanted) load(c);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pages, pageAt.chapter, range.from, range.to, n]);

  // Trims the window to the chapters near the reading line.
  useEffect(() => {
    if (!pages) setRange((r) => keepWindow(r, cur, n));
  }, [cur, n, pages]);

  // Settings, size and window changes keep the spot: it is put back once the new layout is in.
  useLayoutEffect(() => {
    pendingRestore.current = lastSpot.current;
    setRestoreTick((t) => t + 1);
  }, [settingsKey, geoKey, pages]);

  // Scroll mode: the anchor is corrected after every commit, and a pending spot is put back.
  useLayoutEffect(() => {
    if (!pages) {
      correctAnchor();
      const want = pendingRestore.current;
      const sc = scrollRef.current;
      if (want && sc) {
        const c = want.chapter;
        const section = sc.querySelector<HTMLElement>(`[data-chapter="${c}"]`);
        if (section && htmlRef.current[c] === undefined && !failedRef.current[c]) return;
        // A line near the edge of its chapter can only be in the middle with the chapter beside it there too.
        if (want.middle && listOf(range).some((x) => htmlRef.current[x] === undefined && !failedRef.current[x])) return;
        if (section && want.fraction !== undefined) {
          // The slider: the same measure as scrolledPart, so its knob stays under the finger.
          const box = sc.getBoundingClientRect();
          const b = section.getBoundingClientRect();
          const top = box.top + safeRef.current;
          ignoreScrollUntil.current = Date.now() + 150;
          sc.scrollTop += b.top - top + want.fraction * Math.max(0, b.height - (box.bottom - top));
        } else if (section && want.block === 0 && want.char === 0) {
          // The start of a chapter is its title, which is not a block of the text.
          const box = sc.getBoundingClientRect();
          ignoreScrollUntil.current = Date.now() + 150;
          if (c === 0) sc.scrollTop = 0;
          else sc.scrollTop += section.getBoundingClientRect().top - (box.top + safeRef.current + 12);
        } else if (section) {
          const block = findBlock(sc, c, want.block) ?? blocksIn(section).slice(-1)[0] ?? null;
          if (block) {
            const rect = placeRect(block, want.char);
            const box = sc.getBoundingClientRect();
            const room = box.height - safeRef.current - rect.height;
            const line = safeRef.current + (want.middle ? Math.max(READ_LINE, room / 2) : READ_LINE);
            ignoreScrollUntil.current = Date.now() + 150;
            sc.scrollTop += rect.top - (box.top + line);
          } else {
            sc.scrollTop = 0;
          }
        }
        pendingRestore.current = null;
        recordAnchor();
        const asked = userJump.current;
        userJump.current = false;
        emit(asked, true);
      }
    }
  });

  // Pages mode: the page count follows the real layout. Then a pending spot is found in its column.
  useLayoutEffect(() => {
    if (!pages) return;
    const col = colRef.current;
    if (!col || htmlRef.current[pageAt.chapter] === undefined) return;
    const g = geoRef.current;
    const count = viewCount(columnCount(col.scrollWidth, g.layout, g.pad), g.layout.perView);
    if (count !== views) setViews(count);
    if (pageAt.view < 0 || pageAt.view > count - 1) {
      setPageAt((p) => ({ chapter: p.chapter, view: p.view < 0 ? count - 1 : Math.min(p.view, count - 1) }));
    }
    const want = pendingRestore.current;
    if (want && want.chapter === pageAt.chapter) {
      const block = findBlock(col, want.chapter, want.block) ?? blocksIn(col).slice(-1)[0] ?? null;
      if (block) {
        const rect = placeRect(block, want.char);
        const relX = rect.left - col.getBoundingClientRect().left;
        const column = Math.max(0, Math.floor((relX - g.pad + 0.5) / g.layout.step));
        pendingRestore.current = null;
        const target = { chapter: want.chapter, view: viewOfColumn(column, g.layout.perView) };
        restoreTarget.current = target;
        setAnimate(false);
        setPageAt(target);
      } else {
        pendingRestore.current = null;
      }
    } else if (want) {
      setPageAt({ chapter: want.chapter, view: 0 });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pages, pageAt, html[pageAt.chapter], geoKey, settingsKey, tick, restoreTick]);

  // Pages mode: a move reports the place once the view is laid out.
  useLayoutEffect(() => {
    if (!pages || htmlRef.current[pageAt.chapter] === undefined) return;
    const target = restoreTarget.current;
    if (target) {
      if (target.chapter !== pageAt.chapter || target.view !== pageAt.view) return;
      restoreTarget.current = null;
      const asked = userJump.current;
      userJump.current = false;
      emit(asked, true);
      return;
    }
    // While a turned page slides, what is on the screen is still the page before it. The place is taken when it has come
    // to rest. A next turn before that starts the wait again, and is the person's as well.
    const report = () => {
      const user = userTurn.current;
      userTurn.current = false;
      emit(user, false);
    };
    if (!animate) {
      report();
      return;
    }
    const wait = window.setTimeout(report, SLIDE_MS + 30);
    return () => window.clearTimeout(wait);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pages, pageAt, views, html[pageAt.chapter], geoKey, settingsKey]);

  // The box the text is laid out in.
  useLayoutEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const measure = () => setBox({ w: el.clientWidth, h: el.clientHeight });
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Fonts and pictures arriving change the layout: the anchor and the page count follow them.
  useEffect(() => {
    const settle = () => {
      if (!pages) correctAnchor();
      setTick((t) => t + 1);
    };
    const fonts = document.fonts;
    fonts?.addEventListener?.('loadingdone', settle);
    void fonts?.ready.then(settle);
    return () => fonts?.removeEventListener?.('loadingdone', settle);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pages]);

  // The search hit is marked in the text, with the CSS Highlight API when the browser has it.
  useLayoutEffect(() => {
    const root = wrapRef.current;
    if (!root) return;
    clearHighlight(root);
    if (!hit) return;
    const block = findBlock(root, hit.spot.chapter, hit.spot.block);
    const range = block ? rangeInBlock(block, hit.spot.char, hit.len) : null;
    if (!range) return;
    const highlights = HIGHLIGHTS();
    const Ctor = (globalThis as unknown as { Highlight?: new (r: Range) => unknown }).Highlight;
    if (highlights && Ctor) highlights.set(HIGHLIGHT, new Ctor(range));
    else wrapInMarks(range);
  }, [hit, html, cur, range, pageAt, settingsKey, geoKey]);

  const turn = (dir: 1 | -1): boolean => {
    if (!pages) {
      // A person's own scroll: it is reported as a move, so the spot is saved.
      const sc = scrollRef.current;
      if (!sc) return false;
      sc.scrollBy({ top: dir * sc.clientHeight * 0.9, behavior: 'auto' });
      return true;
    }
    const at = pageAtRef.current;
    const shown = at.view < 0 ? Math.max(0, views - 1) : at.view;
    const next = turnPage({ chapter: at.chapter, view: shown }, dir, views, n);
    setDrag(0);
    if (!next) return false;
    userTurn.current = true;
    setAnimate(true);
    setPageAt(next);
    return true;
  };

  const canTurn = (dir: 1 | -1): boolean => {
    const at = pageAtRef.current;
    const shown = at.view < 0 ? Math.max(0, views - 1) : at.view;
    return turnPage({ chapter: at.chapter, view: shown }, dir, views, n) !== null;
  };

  useImperativeHandle(
    ref,
    () => ({
      turn: (dir) => {
        turn(dir);
      },
      step: (dir) => {
        if (!pages) {
          const sc = scrollRef.current;
          if (!sc) return;
          sc.scrollBy({ top: dir * 60 });
          return;
        }
        turn(dir);
      },
      goTo: (spot, middle) => {
        userJump.current = true;
        pendingRestore.current = { ...spot, middle };
        if (!pages) setRange(around(spot.chapter, n));
        else if (spot.chapter !== pageAtRef.current.chapter) setPageAt({ chapter: spot.chapter, view: 0 });
        setRestoreTick((t) => t + 1);
      },
      goFraction: (chapter, fraction) => {
        const count = (htmlRef.current[chapter]?.match(/data-b="/g) ?? []).length;
        const block = count > 0 ? Math.min(count - 1, Math.max(0, Math.round(fraction * (count - 1)))) : 0;
        userJump.current = true;
        pendingRestore.current = { chapter, block, char: 0, text: '', fraction };
        if (!pages) setRange(around(chapter, n));
        else if (chapter !== pageAtRef.current.chapter) setPageAt({ chapter, view: 0 });
        setRestoreTick((t) => t + 1);
      },
      goChapter: (chapter, where) => {
        userJump.current = true;
        if (pages) {
          setAnimate(false);
          setPageAt({ chapter, view: where === 'end' ? -1 : 0 });
          return;
        }
        pendingRestore.current = { chapter, block: where === 'end' ? 1e9 : 0, char: 0, text: '' };
        setRange(around(chapter, n));
        setRestoreTick((t) => t + 1);
      },
      reload: () => reloadLoaded(),
    }),
    // turn reads the latest state through refs, so the handle is built once per window and view count.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [pages, n, views, bookId],
  );

  // The chapters already on screen are read again in one go, so the text changes at once. The reading place is put back
  // as after a change of layout: the last place reported is found again in the new text.
  const reloadLoaded = async () => {
    const keys = Object.keys(htmlRef.current).map(Number);
    if (keys.length === 0) return;
    const fresh = await Promise.all(
      keys.map(async (c) => {
        try {
          return [c, await api.readerChapter(bookId, c)] as const;
        } catch {
          // A chapter that cannot be read keeps the text it had.
          return [c, htmlRef.current[c]] as const;
        }
      }),
    );
    const next: Record<number, string> = {};
    for (const [c, text] of fresh) if (text !== undefined) next[c] = text;
    if (lastSpot.current) pendingRestore.current = { ...lastSpot.current };
    setHtml((prev) => ({ ...prev, ...next }));
    setRestoreTick((t) => t + 1);
  };

  const onScroll = () => {
    if (rafRef.current) return;
    rafRef.current = requestAnimationFrame(() => {
      rafRef.current = 0;
      const user = Date.now() >= ignoreScrollUntil.current;
      const sc = scrollRef.current;
      if (!sc) return;
      const s = snapshot();
      if (!s) return;
      setCur(s.spot.chapter);
      recordAnchor();
      atTop.current = range.from === 0 && sc.scrollTop < 2;
      if (sc.scrollTop + sc.clientHeight > sc.scrollHeight - 1.5 * sc.clientHeight) {
        setRange((r) => (r.to < n - 1 ? { ...r, to: r.to + 1 } : r));
      }
      if (sc.scrollTop < 1.5 * sc.clientHeight) {
        setRange((r) => (r.from > 0 ? { ...r, from: r.from - 1 } : r));
      }
      lastSpot.current = s.spot;
      onMoveRef.current({ place: { spot: s.spot, atEnd: s.atEnd }, fraction: s.fraction, first: s.first, last: s.last, user, restore: false, page: null });
    });
  };

  // The sheet for the word at a screen point. Only text inside a chapter counts.
  const openFixAt = (el: Element, p: { x: number; y: number }) => {
    const block = el.closest<HTMLElement>('[data-b]');
    if (!block || !wrapRef.current?.contains(block)) return;
    const spot = spotFor(block, p.x, p.y);
    if (spot.chapter < 0) return;
    onHoldRef.current(spot);
  };
  const isCoarse = () => (typeof window !== 'undefined' && window.matchMedia ? window.matchMedia('(pointer: coarse)').matches : false);
  // Links and pictures keep their own taps; a press on them does not start a hold.
  const holdSkips = (el: Element) => el.closest('a, img, button, input, textarea, select') !== null;

  const onHoldDown = (e: RPointerEvent<HTMLDivElement>) => {
    // A press that starts a new hold must not leave a click flag behind from an earlier one.
    suppressClick.current = false;
    const t = e.target as Element;
    if (e.pointerType === 'mouse' || e.button !== 0 || holdSkips(t) || !t.closest('[data-b]')) {
      holdRef.current?.cancel();
      holdEl.current = null;
      return;
    }
    holdEl.current = t;
    holdPoint.current = { x: e.clientX, y: e.clientY };
    holdRef.current?.down({ x: e.clientX, y: e.clientY });
  };
  const onHoldMove = (e: RPointerEvent<HTMLDivElement>) => {
    holdRef.current?.move({ x: e.clientX, y: e.clientY });
  };
  const onHoldUp = () => {
    // The tap that ends a hold is not a tap: no bars, no page turn.
    if (holdRef.current?.up()) suppressClick.current = true;
  };
  // Right click on a PC opens the sheet. On a touch screen the long press is the hold, so the browser's menu is kept off.
  const onContext = (e: RMouseEvent<HTMLDivElement>) => {
    const t = e.target as Element;
    if (isCoarse()) {
      e.preventDefault();
      return;
    }
    const sel = window.getSelection?.();
    const range = sel && sel.rangeCount > 0 && !sel.isCollapsed ? sel.getRangeAt(0) : null;
    // Only a click on the selected text itself means the selection.
    const on = range && Array.from(range.getClientRects()).some((r) => e.clientX >= r.left - 2 && e.clientX <= r.right + 2 && e.clientY >= r.top - 2 && e.clientY <= r.bottom + 2);
    if (on && onSelected && wrapRef.current) {
      const picked = selectedSpan(wrapRef.current, range);
      if (picked === 'chapters') {
        e.preventDefault();
        onNoticeRef.current('Select text in one chapter at a time.');
        return;
      }
      if (picked) {
        e.preventDefault();
        onSelected({ ...picked, range: range.cloneRange(), x: e.clientX, y: e.clientY });
        return;
      }
    }
    if (holdSkips(t) || !t.closest('[data-b]')) return;
    e.preventDefault();
    openFixAt(t, { x: e.clientX, y: e.clientY });
  };
  // Double click on a PC opens the sheet too; the word is the one under the pointer.
  const onDouble = (e: RMouseEvent<HTMLDivElement>) => {
    const t = e.target as Element;
    if (isCoarse() || holdSkips(t)) return;
    openFixAt(t, { x: e.clientX, y: e.clientY });
  };

  const onClick = (e: RMouseEvent<HTMLDivElement>) => {
    if (suppressClick.current) {
      suppressClick.current = false;
      return;
    }
    const target = e.target as HTMLElement;
    // Links in the chapter open outside the app. The reader's own links (the end of the fic) keep their route.
    const link = target.closest('.reader-text a[href]') as HTMLAnchorElement | null;
    if (link) {
      e.preventDefault();
      const href = link.getAttribute('href') ?? '';
      if (/^https?:\/\//i.test(href)) {
        api.openUrl(href).catch(() => onNoticeRef.current('This link could not be opened.'));
      }
      return;
    }
    if (target.closest('button, input, textarea, select')) return;
    if (window.getSelection && !window.getSelection()?.isCollapsed) return;
    if (!pages) {
      onTapRef.current('any');
      return;
    }
    const rect = viewRef.current?.getBoundingClientRect();
    if (!rect || rect.width === 0) return;
    const x = (e.clientX - rect.left) / rect.width;
    if (x < 1 / 3) turn(-1);
    else if (x > 2 / 3) turn(1);
    else onTapRef.current('middle');
  };

  const onPointerDown = (e: RPointerEvent<HTMLDivElement>) => {
    // A swipe is not followed by a click, so a flag left by it must not hide the next tap.
    suppressClick.current = false;
    if (!pages || e.button !== 0) return;
    gesture.current = { x: e.clientX, y: e.clientY, t: Date.now(), touch: e.pointerType !== 'mouse', moved: 0 };
  };
  const onPointerMove = (e: RPointerEvent<HTMLDivElement>) => {
    const g = gesture.current;
    if (!g) return;
    const dx = e.clientX - g.x;
    const dy = e.clientY - g.y;
    g.moved = Math.max(g.moved, Math.hypot(dx, dy));
    if (!g.touch || Math.abs(dx) <= Math.abs(dy)) return;
    // The page follows the finger. At the ends of the fic it only stretches a little.
    const dir: 1 | -1 = dx < 0 ? 1 : -1;
    setAnimate(false);
    setDrag(canTurn(dir) ? dx : dx * 0.3);
  };
  const onPointerUp = (e: RPointerEvent<HTMLDivElement>) => {
    const g = gesture.current;
    gesture.current = null;
    if (!g) return;
    if (g.moved > 8) suppressClick.current = true;
    if (!g.touch) return;
    const dx = e.clientX - g.x;
    const dt = Math.max(1, Date.now() - g.t);
    const width = box.w;
    const flick = Math.abs(dx) > 30 && Math.abs(dx) / dt > 0.5;
    if (Math.abs(dx) > width * 0.2 || flick) {
      if (turn(dx < 0 ? 1 : -1)) return;
    }
    setAnimate(true);
    setDrag(0);
  };
  const onWheel = (e: RWheelEvent<HTMLDivElement>) => {
    if (!pages) return;
    const d = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
    if (Math.abs(d) < 4 || Date.now() < wheelLock.current) return;
    wheelLock.current = Date.now() + 250;
    turn(d > 0 ? 1 : -1);
  };

  const side = wide ? 0 : PHONE_PADDING[settings.margins];
  const measure = wide ? pcMeasure(settings.margins, box.w) : undefined;
  const shownView = pageAt.view < 0 ? Math.max(0, views - 1) : pageAt.view;
  const translate = pages ? translateFor(shownView, geo.layout) + drag : 0;
  const rootStyle: CSSProperties = {
    fontSize: `${settings.size}px`,
    lineHeight: LINE_SPACING[settings.spacing],
    fontFamily,
    overflowWrap: 'anywhere',
    hyphens: settings.justify ? 'auto' : 'manual',
  };

  const chapterBody = (c: number) => {
    if (failed[c]) {
      return (
        <div className="flex flex-col items-start gap-3">
          <p role="alert">This chapter could not be opened.</p>
          <button
            type="button"
            className="inline-flex min-h-11 items-center rounded-lg border px-4 text-sm"
            style={{ borderColor: 'var(--r-muted)', color: 'var(--r-text)' }}
            onClick={() => {
              setFailed((f) => ({ ...f, [c]: false }));
              load(c);
            }}
          >
            Try again
          </button>
        </div>
      );
    }
    const text = html[c];
    if (text === undefined) return <p style={{ color: 'var(--r-muted)' }}>Opening</p>;
    const title = chapters[c]?.title ?? '';
    return (
      <>
        {!startsWithTitle(text, title) && (
          <h2 className="mb-6 font-semibold" style={{ fontSize: '1.35em', lineHeight: 1.3 }}>
            {title}
          </h2>
        )}
        <ChapterText html={text} />
      </>
    );
  };

  return (
    <div
      ref={wrapRef}
      className="reader-root absolute inset-0"
      lang="en"
      style={rootStyle}
      onLoadCapture={() => {
        if (!pages) correctAnchor();
        setTick((t) => t + 1);
      }}
      onPointerDown={onHoldDown}
      onPointerMove={onHoldMove}
      onPointerUp={onHoldUp}
      onPointerCancel={() => holdRef.current?.cancel()}
      onContextMenu={onContext}
      onDoubleClick={onDouble}
    >
      {!pages && (
        <div
          ref={scrollRef}
          onScroll={onScroll}
          onClick={onClick}
          className="absolute inset-0 overflow-y-auto"
          style={{ overflowAnchor: 'none' }}
        >
          <div style={{ maxWidth: measure, margin: '0 auto', padding: wide ? `${48 + safeTop}px 24px 140px` : `${12 + safeTop}px ${side}px 140px` }}>
            {listOf(range).map((c) => (
              <section key={c} data-chapter={c} style={{ marginTop: c === range.from ? 0 : '4em' }}>
                {chapterBody(c)}
              </section>
            ))}
            {range.to === n - 1 && <div style={{ marginTop: '4em' }}>{endNote}</div>}
          </div>
        </div>
      )}
      {pages && (
        <div
          ref={viewRef}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
          onClick={onClick}
          onWheel={onWheel}
          className="absolute inset-0 overflow-hidden"
          style={{ touchAction: 'pan-y' }}
        >
          {/* Clips to the page area: the next page sits beside this one and must not show at the window's edge. */}
          <div className="absolute overflow-hidden" style={{ top: PAGE_PAD_Y + safeTop, left: geo.offsetLeft, width: geo.contentW, height: geo.colH }}>
          <div
            ref={colRef}
            className="reader-cols absolute"
            style={{
              top: 0,
              left: 0,
              width: geo.contentW,
              height: geo.colH,
              boxSizing: 'border-box',
              paddingLeft: geo.pad,
              paddingRight: geo.pad,
              columnWidth: geo.layout.column,
              columnGap: geo.layout.gap,
              transform: `translate3d(${translate}px, 0, 0)`,
              transition: animate ? `transform ${SLIDE_MS}ms ease-out` : 'none',
              willChange: 'transform',
            }}
          >
            <section data-chapter={pageAt.chapter}>{chapterBody(pageAt.chapter)}</section>
            {pageAt.chapter === n - 1 && <div>{endNote}</div>}
          </div>
          </div>
        </div>
      )}
    </div>
  );
});

