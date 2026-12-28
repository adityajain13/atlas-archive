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

// Takes a row out of a list, and `others` that are on the screen with it. `remove` changes the list at once; a picture of the row flies off to one side, and what is
// under it slides up into the gap. `strike` is text in the row to draw a line through first. Everything that stands in
// the list and must move along has data-flip.
export function leave(row: HTMLElement | null, side: 'left' | 'right', remove: () => void, strike?: Element | null, others: HTMLElement[] = []): void {
  if (!row || !canMove()) {
    remove();
    return;
  }
  const box = row.getBoundingClientRect();
  const more = others.map((el) => ({ box: el.getBoundingClientRect(), el: el.cloneNode(true) as HTMLElement }));
  const lines = strike ? linesOf(strike, box) : [];

  // What is on the screen under the row, or will be when it is gone.
  const all = [...document.querySelectorAll<HTMLElement>('[data-flip]')];
  const reach = window.innerHeight + more.reduce((sum, m) => sum + m.box.height, box.height);
  const under: { el: HTMLElement; top: number }[] = [];
  for (const el of all.slice(all.indexOf(row) + 1)) {
    if (under.some((u) => u.el.contains(el))) continue;
    const { top } = el.getBoundingClientRect();
    if (top > reach) break;
    under.push({ el, top });
  }
  const ghost = row.cloneNode(true) as HTMLElement;
  for (const u of under) closing.get(u.el)?.cancel();

  flushSync(remove);

  const wait = lines.length > 0 ? STRIKE_MS : 0;
  // All positions are read before anything is written.
  const moves = under.filter((u) => u.el.isConnected).map((u) => ({ el: u.el, by: u.top - u.el.getBoundingClientRect().top }));
  for (const { el, by } of moves) {
    if (Math.abs(by) < 1) continue;
    const anim = el.animate([{ transform: `translate3d(0, ${by}px, 0)` }, { transform: 'none' }], {
      duration: CLOSE_MS,
      delay: wait + 100,
      easing: 'cubic-bezier(0.2, 0, 0, 1)',
      fill: 'backwards',
    });
    closing.set(el, anim);
  }

  place(ghost, box);
  for (const m of more) {
    place(m.el, m.box);
    document.body.append(m.el);
    fly(m.el, side, 0);
  }
  lines.forEach((l, i) => {
    const pen = document.createElement('span');
    pen.className = 'strike';
    Object.assign(pen.style, { left: `${l.left}px`, top: `${l.top}px`, width: `${l.width}px` });
    ghost.append(pen);
    pen.animate([{ transform: 'scaleX(0)' }, { transform: 'scaleX(1)' }], {
      duration: STRIKE_MS / lines.length,
      delay: (STRIKE_MS / lines.length) * i,
      fill: 'both',
    });
  });
  document.body.append(ghost);
  fly(ghost, side, wait);
}

// Makes the picture of a row stand where the row was.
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
}

function fly(ghost: HTMLElement, side: 'left' | 'right', wait: number) {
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
