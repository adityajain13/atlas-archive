import { flushSync } from 'react-dom';

// Whether things may move: not when the device asks for less motion, nor where the engine has no animations.
export function canMove(): boolean {
  if (typeof Element === 'undefined' || typeof Element.prototype.animate !== 'function') return false;
  return !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}

// Only transform and opacity are animated here: the graphics chip moves those on its own, at the full rate of the
// screen, also while the page is busy. Sizes and margins would lay out the whole list again on every frame.
const LEAVE_MS = 240;
const CLOSE_MS = 300;
const STRIKE_MS = 140;
// The moves still going, so that a quick second answer goes on from where the rows are.
const closing = new WeakMap<Element, Animation>();

// Whether something can be seen now. What is in a closed fold has a place on the page too, but is not drawn.
export function onScreen(el: HTMLElement | null | undefined): el is HTMLElement {
  if (!el || el.checkVisibility?.() === false) return false;
  const r = el.getBoundingClientRect();
  return r.bottom > 0 && r.top < window.innerHeight;
}

export type Side = 'left' | 'right';

// Takes one row out of a list. `remove` changes the list at once; a picture of the row flies off to one side, and what
// is under it slides up into the gap. `strike` is text in the row to draw a line through first. Everything that stands
// in the list and must move along has data-flip.
export function leave(row: HTMLElement | null, side: Side, remove: () => void, strike?: Element | null): void {
  if (!row || !canMove()) {
    remove();
    return;
  }
  const box = row.getBoundingClientRect();
  const lines = strike ? linesOf(strike, box) : [];

  const under = below(row, box.height);
  const ghost = row.cloneNode(true) as HTMLElement;

  noAnchor(CLOSE_MS + 250);
  flushSync(remove);

  const wait = lines.length > 0 ? STRIKE_MS : 0;
  closeUp(under, wait + 100, CLOSE_MS);

  place(ghost, box);
  strikeOut(ghost, lines, 0, STRIKE_MS);
  fly(ghost, side, wait);
}

interface Swept {
  row: HTMLElement;
  side: Side;
  strike: Element | null;
}

// Takes several rows out one after the other, `step` ms apart: each is struck through and flies off, and then the list
// closes up. `remove` changes the list at once, and pictures of the rows stand in for them until their turn. Resolves
// when the next can begin.
export function sweep(rows: Swept[], step: number, remove: () => void): Promise<void> {
  if (rows.length === 0 || !canMove()) {
    remove();
    return Promise.resolve();
  }
  const strikeMs = Math.min(STRIKE_MS, step * 1.3);
  const closeMs = Math.min(CLOSE_MS, 90 + step);
  const gone = rows.map((r) => {
    const box = r.row.getBoundingClientRect();
    return { ...r, box, lines: r.strike ? linesOf(r.strike, box) : [], ghost: r.row.cloneNode(true) as HTMLElement };
  });
  // A title, fold or button that goes with its last row stays until that row has left, and not before.
  const section = (el: Element) => el.closest('section');
  const around = [...document.querySelectorAll<HTMLElement>('[data-flip]')].flatMap((el) => {
    if (rows.some((r) => el.contains(r.row))) return [];
    const box = el.getBoundingClientRect();
    // One for screen readers only has no picture.
    if (box.width < 2 || !onScreen(el)) return [];
    return [{ el, box, last: rows.map((r) => section(r.row)).lastIndexOf(section(el)) }];
  });
  const under = below(rows[0].row, gone.reduce((sum, g) => sum + g.box.height, 0), new Set(rows.map((r) => r.row)));

  const close = (gone.length - 1) * step + strikeMs + 20;
  noAnchor(close + closeMs * 0.7);
  flushSync(remove);

  closeUp(under, close, closeMs);
  gone.forEach((g, i) => {
    place(g.ghost, g.box);
    // The first is on top, so that none flies behind the ones still waiting.
    g.ghost.style.zIndex = String(15 + gone.length - i);
    strikeOut(g.ghost, g.lines, i * step, strikeMs);
    fly(g.ghost, g.side, i * step + (g.lines.length > 0 ? strikeMs : 0));
  });
  for (const { el, box, last } of around) {
    if (el.isConnected) continue;
    const ghost = el.cloneNode(true) as HTMLElement;
    place(ghost, box);
    const end = () => ghost.remove();
    const delay = (last < 0 ? gone.length - 1 : last) * step + strikeMs;
    ghost.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 120, delay, fill: 'forwards' }).finished.then(end, end);
  }
  // By then the slide is all but done, and the next sweep takes over from where the rows are.
  return new Promise((done) => setTimeout(done, close + closeMs * 0.7));
}

// What is on the screen under a row, or will be when `room` pixels above it are gone. A slide still going stops where
// it is.
function below(row: HTMLElement, room: number, not?: Set<HTMLElement>) {
  const all = [...document.querySelectorAll<HTMLElement>('[data-flip]')];
  // More than the rows alone, as their titles and the gaps between them go too.
  const reach = window.innerHeight + room * 1.5 + 300;
  const under: { el: HTMLElement; top: number }[] = [];
  for (const el of all.slice(all.indexOf(row) + 1)) {
    if (not?.has(el) || under.some((u) => u.el.contains(el))) continue;
    const { top } = el.getBoundingClientRect();
    if (top > reach) break;
    under.push({ el, top });
  }
  for (const u of under) closing.get(u.el)?.cancel();
  return under;
}

// Slides what was under a row from where it stood to where it is now.
function closeUp(under: { el: HTMLElement; top: number }[], delay: number, duration: number) {
  // All positions are read before anything is written.
  const moves = under.filter((u) => u.el.isConnected).map((u) => ({ el: u.el, by: u.top - u.el.getBoundingClientRect().top }));
  for (const { el, by } of moves) {
    if (Math.abs(by) < 1) continue;
    const anim = el.animate([{ transform: `translate3d(0, ${by}px, 0)` }, { transform: 'none' }], {
      duration,
      delay,
      easing: 'cubic-bezier(0.2, 0, 0, 1)',
      fill: 'backwards',
    });
    closing.set(el, anim);
  }
}

// Draws the pen's line through each line of a text, one after the other.
function strikeOut(ghost: HTMLElement, lines: { left: number; top: number; width: number }[], wait: number, ms: number) {
  lines.forEach((l, i) => {
    const pen = document.createElement('span');
    pen.className = 'strike';
    Object.assign(pen.style, { left: `${l.left}px`, top: `${l.top}px`, width: `${l.width}px` });
    ghost.append(pen);
    pen.animate([{ transform: 'scaleX(0)' }, { transform: 'scaleX(1)' }], {
      duration: ms / lines.length,
      delay: wait + (ms / lines.length) * i,
      fill: 'both',
    });
  });
}

// Puts the picture of a row on the page, where the row was.
function place(ghost: HTMLElement, box: DOMRect) {
  ghost.setAttribute('aria-hidden', 'true');
  ghost.inert = true;
  ghost.removeAttribute('data-flip');
  ghost.querySelectorAll('[id]').forEach((el) => el.removeAttribute('id'));
  Object.assign(ghost.style, {
    position: 'fixed',
    left: `${box.left}px`,
    top: `${box.top}px`,
    width: `${box.width}px`,
    height: `${box.height}px`,
    margin: '0',
    zIndex: '15',
    contentVisibility: 'visible',
    pointerEvents: 'none',
    willChange: 'transform, opacity',
    listStyle: 'none',
  });
  document.body.append(ghost);
  // A copy starts its own style animations again, such as the pen over a word. In the row they were done.
  for (const a of ghost.getAnimations({ subtree: true })) {
    if (a.effect?.getComputedTiming().endTime !== Infinity) a.finish();
  }
}

// When rows go, the browser moves the page to keep a row of its own choice in place, on top of the slide here. Not while
// that slide is on.
let anchor: ReturnType<typeof setTimeout> | undefined;
function noAnchor(ms: number) {
  document.body.style.setProperty('overflow-anchor', 'none');
  clearTimeout(anchor);
  anchor = setTimeout(() => document.body.style.removeProperty('overflow-anchor'), ms);
}

// Draws a change over a row, such as a line that comes in, and keeps the row where it is seen. At the top of the page
// there is nothing to scroll, and the row moves down.
export function holdRow(row: HTMLElement | null, change: () => void): void {
  noAnchor(50);
  const at = row?.getBoundingClientRect().top ?? 0;
  flushSync(change);
  if (row && window.scrollY > 0) window.scrollBy(0, row.getBoundingClientRect().top - at);
}

// Keeps the page as tall as it is, so that rows that go do not make it jump up. The returned function lets go of it, and
// first glides to where the shorter page ends.
export function holdHeight(): () => void {
  if (!canMove()) return () => {};
  stopGlide?.();
  const { body, documentElement: root } = document;
  const height = `${root.scrollHeight}px`;
  body.style.minHeight = height;
  return () => {
    const at = window.scrollY;
    body.style.minHeight = '';
    // Measuring the shorter page also moves it there at once, so it is put back for the glide.
    const end = Math.max(0, root.scrollHeight - window.innerHeight);
    if (at <= end) return;
    body.style.minHeight = height;
    window.scrollTo(0, at);
    glide(
      () => end - window.scrollY,
      () => (body.style.minHeight = ''),
    );
  };
}

function fly(ghost: HTMLElement, side: Side, wait: number) {
  const x = side === 'left' ? -1 : 1;
  const gone = () => ghost.remove();
  ghost
    .animate(
      [
        { transform: 'none', opacity: 1 },
        { transform: `translate3d(${x * 70}%, 0, 0) rotate(${x * 2}deg)`, opacity: 0 },
      ],
      { duration: LEAVE_MS, delay: wait, easing: 'cubic-bezier(0.4, 0, 0.9, 0.6)', fill: 'forwards' },
    )
    .finished.then(gone, gone);
}

// The lines a text takes on the screen, from the corner of its row. The part cut off by "Show more" has none.
function linesOf(text: Element, row: DOMRect) {
  const seen = (text.parentElement ?? text).getBoundingClientRect();
  return [...text.getClientRects()]
    .filter((r) => r.width > 1 && r.bottom <= seen.bottom + 2)
    .map((r) => ({ left: r.left - row.left, top: r.top - row.top + r.height * 0.52, width: r.width }));
}

// How fast the page closes in on a row: most of the way in this many milliseconds.
const GLIDE_MS = 70;
let frame = 0;
let stopGlide: (() => void) | null = null;

// Scrolls the page so that a row stands in the middle of the room under `top`, the bars that stay at the top. With no
// row it goes to the start of the page. The way
// that is left is measured again on every frame: rows off the screen have only a guessed height until they are drawn,
// and a second press while the page still moves just gives it a new end.
export function glideTo(row: HTMLElement | null, top = 0): void {
  stopGlide?.();
  const left = () => {
    if (!row) return -window.scrollY;
    const box = row.getBoundingClientRect();
    const room = window.innerHeight - top;
    // One too tall for the room is shown from its start.
    return box.height > room - 32 ? box.top - top - 16 : box.top + box.height / 2 - (top + room / 2);
  };
  if (!canMove()) {
    const way = left();
    if (Math.abs(way) >= 1) window.scrollBy(0, way);
    return;
  }
  glide(() => (!row || row.isConnected ? left() : 0));
}

// Moves the page until `left`, the way still to go, is none. The person's own scrolling ends it.
function glide(left: () => number, done?: () => void): void {
  stopGlide?.();
  const events = ['wheel', 'touchstart', 'pointerdown'] as const;
  const stop = () => {
    cancelAnimationFrame(frame);
    for (const e of events) window.removeEventListener(e, stop);
    stopGlide = null;
    done?.();
  };
  stopGlide = stop;
  for (const e of events) window.addEventListener(e, stop, { passive: true });
  let last = performance.now();
  const step = (now: number) => {
    const way = left();
    const before = window.scrollY;
    // The last pixels are taken whole, as a part of a pixel may not move the page at all.
    const by = way * (1 - Math.exp(-Math.min(50, Math.max(1, now - last)) / GLIDE_MS));
    last = now;
    window.scrollTo(0, before + (Math.abs(by) < 1 ? Math.sign(way) * Math.min(1, Math.abs(way)) : by));
    // There, or at an end of the page.
    if (Math.abs(way) < 1 || window.scrollY === before) stop();
    else frame = requestAnimationFrame(step);
  };
  frame = requestAnimationFrame(step);
}

type WithTransition = Document & { startViewTransition?: (change: () => Promise<void>) => { finished: Promise<void> } };

// The longest wait for the fic page to have its cover. The screen stands still meanwhile, so it is short.
const HERO_WAIT = 250;

let flying = false;
// True while a cover flies: the page then comes in with it, and not by its own animation.
export const isFlying = () => flying;

// Opens a fic page with its cover flying from the shelf to its place on the page. Returns false when it cannot, and the
// link then opens the usual way.
export function openWithCover(cover: HTMLElement | null, open: () => void): boolean {
  const doc = document as WithTransition;
  if (!cover || !doc.startViewTransition || !canMove()) return false;
  cover.style.setProperty('view-transition-name', 'fic-cover');
  flying = true;
  const { finished } = doc.startViewTransition(async () => {
    cover.style.removeProperty('view-transition-name');
    flushSync(open);
    const until = performance.now() + HERO_WAIT;
    let hero: HTMLElement | null = null;
    while (!hero && performance.now() < until) {
      hero = document.querySelector<HTMLElement>('[data-hero-cover]');
      if (!hero) await new Promise((r) => setTimeout(r, 10));
    }
    // The picture is ready before the page is shown, so that it does not blink on landing.
    await Promise.race([hero?.querySelector('img')?.decode?.().catch(() => {}), new Promise((r) => setTimeout(r, 80))]);
    hero?.style.setProperty('view-transition-name', 'fic-cover');
  });
  const tidy = () => {
    flying = false;
    document.querySelector<HTMLElement>('[data-hero-cover]')?.style.removeProperty('view-transition-name');
  };
  finished.then(tidy, tidy);
  return true;
}
