import { flushSync } from 'react-dom';

// Whether things may move: not when the device asks for less motion, nor where the engine has no animations.
export function canMove(): boolean {
  if (typeof Element === 'undefined' || typeof Element.prototype.animate !== 'function') return false;
  return !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}

// Slides a row off to one side and closes the gap it leaves. Resolves when the row can be taken out of the list.
// `putBack` undoes it, for an answer that could not be saved.
export function slideAway(row: HTMLElement | null, side: 'left' | 'right', delay = 0): { done: Promise<void>; putBack: () => void } {
  if (!row || !canMove()) return { done: Promise.resolve(), putBack: () => {} };
  const { paddingTop, paddingBottom } = getComputedStyle(row);
  const gap = parseFloat(getComputedStyle(row.parentElement ?? row).rowGap) || 0;
  const x = side === 'left' ? -56 : 56;
  const full = { height: `${row.offsetHeight}px`, marginBottom: '0px', paddingTop, paddingBottom };
  const gone = { transform: `translateX(${x}px) rotate(${x / 40}deg)`, opacity: 0 };
  row.style.overflow = 'hidden';
  row.style.pointerEvents = 'none';
  const anim = row.animate(
    [
      { transform: 'none', opacity: 1, ...full },
      { ...gone, ...full, offset: 0.6 },
      { ...gone, height: '0px', marginBottom: `${-gap}px`, paddingTop: '0px', paddingBottom: '0px' },
    ],
    { duration: 260, delay, easing: 'ease-in-out', fill: 'forwards' },
  );
  return {
    done: anim.finished.then(
      () => undefined,
      () => undefined,
    ),
    putBack: () => {
      anim.cancel();
      row.style.overflow = '';
      row.style.pointerEvents = '';
    },
  };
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
