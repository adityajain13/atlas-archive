import { useEffect, type RefObject } from 'react';

// A sheet on a phone goes away when it is pulled down: from its top at any time, and from its list once that is at
// the top. A short pull springs back.
const START = 8;
const FAR = 110;
const FAST = 0.5; // px per ms

export function useSwipeAway(sheet: RefObject<HTMLElement | null>, on: boolean, close: RefObject<() => void>) {
  useEffect(() => {
    const el = sheet.current;
    if (!el || !on) return;
    let from: { x: number; y: number; t: number; list: HTMLElement | null } | null = null;
    let pulling = false;
    let dy = 0;
    let timer = 0;

    const start = (e: TouchEvent) => {
      const target = e.target as HTMLElement;
      // Two fingers, a slider and a text box have uses of their own for a drag.
      if (e.touches.length !== 1 || timer || target.closest('input[type="range"], textarea')) {
        from = null;
        return;
      }
      const t = e.touches[0];
      from = { x: t.clientX, y: t.clientY, t: e.timeStamp, list: target.closest<HTMLElement>('[data-scroller]') };
      pulling = false;
      dy = 0;
    };
    const move = (e: TouchEvent) => {
      if (!from) return;
      const t = e.touches[0];
      const down = t.clientY - from.y;
      if (!pulling) {
        const side = Math.abs(t.clientX - from.x);
        if (Math.max(Math.abs(down), side) < START) return;
        // Sideways, upwards, or a list that still has something above: an ordinary scroll.
        if (down <= side || (from.list && from.list.scrollTop > 0)) {
          from = null;
          return;
        }
        pulling = true;
        el.style.transition = 'none';
      }
      if (e.cancelable) e.preventDefault();
      dy = Math.max(0, down);
      el.style.transform = `translateY(${dy}px)`;
    };
    const end = (e: TouchEvent) => {
      if (!from || !pulling) {
        from = null;
        return;
      }
      const speed = dy / Math.max(1, e.timeStamp - from.t);
      from = null;
      pulling = false;
      el.style.transition = 'transform 180ms ease-out';
      if (e.type === 'touchend' && (dy > FAR || (dy > 30 && speed > FAST))) {
        el.style.transform = 'translateY(100%)';
        timer = window.setTimeout(() => close.current?.(), 170);
      } else {
        el.style.transform = '';
      }
    };

    el.addEventListener('touchstart', start, { passive: true });
    el.addEventListener('touchmove', move, { passive: false });
    el.addEventListener('touchend', end);
    el.addEventListener('touchcancel', end);
    return () => {
      window.clearTimeout(timer);
      el.removeEventListener('touchstart', start);
      el.removeEventListener('touchmove', move);
      el.removeEventListener('touchend', end);
      el.removeEventListener('touchcancel', end);
    };
  }, [sheet, on, close]);
}
