import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent, type PointerEvent } from 'react';
import { flushSync } from 'react-dom';
import { canMove } from './motion';

const EASE = 'cubic-bezier(0.2, 0, 0, 1)';
// How far a finger goes before it is a swipe, and how fast it must be for a short one to count, in px and px a ms.
const START = 10;
const FLICK = 0.35;

interface Drag {
  id: number;
  x: number;
  y: number;
  dx: number;
  on: boolean;
  trail: { x: number; t: number }[];
}

// Tabs whose panels lie side by side. A finger drags the panel, with the next one coming in beside it and the line under
// the tabs going along; a press on a tab slides the same way. The panels share the page's scroll, and each keeps its
// own place. `under` is where the panels begin when the tabs are stuck to the top.
export function useSwipeTabs<T extends string>(tabs: T[], current: T, pick: (tab: T) => void, under: () => number) {
  const box = useRef<HTMLDivElement>(null);
  const strip = useRef<HTMLDivElement>(null);
  const line = useRef<HTMLSpanElement>(null);
  const panels = useRef(new Map<T, HTMLElement>());
  const drag = useRef<Drag | null>(null);
  const moving = useRef(false);
  const swallow = useRef(false);
  const places = useRef(new Map<T, number>());
  // The panels that are on the page. The others are added a moment later, so that they are ready for a swipe.
  const [near, setNear] = useState(false);

  useEffect(() => {
    if (!canMove()) return;
    const t = setTimeout(() => setNear(true), 600);
    return () => clearTimeout(t);
  }, []);

  const lineAt = useCallback((tab: T) => {
    const el = strip.current?.querySelector<HTMLElement>(`[data-tab="${tab}"]`);
    return { left: el?.offsetLeft ?? 0, width: el?.offsetWidth ?? 0 };
  }, []);
  const lineStyle = (at: { left: number; width: number }) => `translateX(${at.left}px) scaleX(${at.width})`;

  // The counts change the widths, so the line is put right after every render.
  useLayoutEffect(() => {
    if (line.current && !moving.current && !drag.current?.on) line.current.style.transform = lineStyle(lineAt(current));
  });

  const targetScroll = useCallback(
    (tab: T) => {
      const top = (box.current?.getBoundingClientRect().top ?? 0) + window.scrollY;
      const stuck = top - under();
      // With the title still in sight the page stays as it is. Past it, each panel comes back to its own place.
      return window.scrollY < stuck - 1 ? window.scrollY : Math.max(places.current.get(tab) ?? stuck, stuck);
    },
    [under],
  );

  // Puts another panel beside this one, at the height where it will be after the switch.
  const lay = useCallback(
    (tab: T) => {
      const el = panels.current.get(tab);
      if (!el || tab === current) return;
      Object.assign(el.style, { display: 'block', position: 'absolute', left: '0', right: '0', top: `${window.scrollY - targetScroll(tab)}px` });
    },
    [current, targetScroll],
  );

  const shift = useCallback(
    (dx: number, shown: T[]) => {
      const width = box.current?.offsetWidth ?? 1;
      const here = tabs.indexOf(current);
      for (const tab of shown) {
        const el = panels.current.get(tab);
        if (el) el.style.transform = `translate3d(${dx + (tabs.indexOf(tab) - here) * width}px, 0, 0)`;
      }
      const to = tabs[here + (dx < 0 ? 1 : -1)];
      if (!line.current) return;
      const a = lineAt(current);
      const b = to ? lineAt(to) : a;
      const p = Math.min(1, Math.abs(dx) / width);
      line.current.style.transform = lineStyle({ left: a.left + (b.left - a.left) * p, width: a.width + (b.width - a.width) * p });
    },
    [current, lineAt, tabs],
  );

  const clear = () => {
    for (const el of panels.current.values()) el.style.cssText = '';
  };

  // Slides the rest of the way to a tab, or back to this one, and makes the switch at the end.
  const settle = useCallback(
    async (to: T, dx: number, shown: T[]) => {
      moving.current = true;
      const width = box.current?.offsetWidth ?? 1;
      const here = tabs.indexOf(current);
      // Tabs that are not neighbours still pass each other by one width only.
      const side = Math.sign(tabs.indexOf(to) - here);
      const end = -side * width;
      const options: KeyframeAnimationOptions = { duration: Math.max(160, 300 * Math.min(1, Math.abs(end - dx) / width)), easing: EASE, fill: 'forwards' };
      const all: Animation[] = [];
      for (const tab of shown) {
        const el = panels.current.get(tab);
        if (!el) continue;
        const at = (tab === to && to !== current ? side : tabs.indexOf(tab) - here) * width;
        all.push(el.animate([{ transform: `translate3d(${dx + at}px, 0, 0)` }, { transform: `translate3d(${end + at}px, 0, 0)` }], options));
      }
      const goal = lineStyle(lineAt(to));
      if (line.current) all.push(line.current.animate([{ transform: line.current.style.transform }, { transform: goal }], options));
      await Promise.all(all.map((a) => a.finished.catch(() => undefined)));
      if (to !== current) {
        const y = targetScroll(to);
        places.current.set(current, window.scrollY);
        flushSync(() => pick(to));
        clear();
        window.scrollTo(0, y);
      } else clear();
      if (line.current) line.current.style.transform = goal;
      all.forEach((a) => a.cancel());
      moving.current = false;
    },
    [current, lineAt, pick, tabs, targetScroll],
  );

  const go = useCallback(
    (to: T) => {
      if (to === current || moving.current) return;
      if (!canMove() || !box.current) {
        pick(to);
        return;
      }
      if (!panels.current.has(to)) flushSync(() => setNear(true));
      lay(to);
      void settle(to, 0, [current, to]);
    },
    [current, lay, pick, settle],
  );

  const beside = () => {
    const here = tabs.indexOf(current);
    return [tabs[here - 1], current, tabs[here + 1]].filter((t): t is T => t !== undefined);
  };

  const onPointerDown = (e: PointerEvent) => {
    swallow.current = false;
    if (e.pointerType !== 'touch' || !e.isPrimary || moving.current || !canMove()) return;
    if ((e.target as Element).closest('input, textarea')) return;
    drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, dx: 0, on: false, trail: [] };
  };

  const onPointerMove = (e: PointerEvent) => {
    const d = drag.current;
    if (!d || e.pointerId !== d.id) return;
    const dx = e.clientX - d.x;
    if (!d.on) {
      if (Math.abs(dx) < START) return;
      if (Math.abs(dx) < Math.abs(e.clientY - d.y) * 1.2) {
        drag.current = null;
        return;
      }
      d.on = true;
      // The swipe begins where the finger is now, so that the panel does not jump.
      d.x = e.clientX;
      box.current?.setPointerCapture(d.id);
      if (!near) flushSync(() => setNear(true));
      beside().forEach(lay);
    }
    const raw = e.clientX - d.x;
    const next = tabs[tabs.indexOf(current) + (raw < 0 ? 1 : -1)];
    // With nothing on that side the panel gives a little, and no more.
    d.dx = next ? raw : raw * 0.2;
    d.trail.push({ x: e.clientX, t: e.timeStamp });
    while (d.trail.length > 2 && e.timeStamp - d.trail[0].t > 90) d.trail.shift();
    shift(d.dx, beside());
  };

  const end = (e: PointerEvent, cancelled: boolean) => {
    const d = drag.current;
    if (!d || e.pointerId !== d.id) return;
    drag.current = null;
    if (!d.on) return;
    // The lifted finger is not a press on the button under it.
    swallow.current = true;
    const width = box.current?.offsetWidth ?? 1;
    const from = d.trail[0];
    const speed = from && e.timeStamp > from.t ? (e.clientX - from.x) / (e.timeStamp - from.t) : 0;
    const next = tabs[tabs.indexOf(current) + (d.dx < 0 ? 1 : -1)];
    const flicked = Math.abs(speed) > FLICK && Math.sign(speed) === Math.sign(d.dx);
    const turnedBack = Math.abs(speed) > FLICK && Math.sign(speed) !== Math.sign(d.dx);
    const goes = !cancelled && next !== undefined && !turnedBack && (flicked || Math.abs(d.dx) > width * 0.4);
    void settle(goes ? next : current, d.dx, beside());
  };

  return {
    go,
    line,
    strip,
    shown: (tab: T) => tab === current || near,
    panel: (tab: T) => (el: HTMLElement | null) => void (el ? panels.current.set(tab, el) : panels.current.delete(tab)),
    area: {
      ref: box,
      onPointerDown,
      onPointerMove,
      onPointerUp: (e: PointerEvent) => end(e, false),
      onPointerCancel: (e: PointerEvent) => end(e, true),
      onClickCapture: (e: MouseEvent) => {
        if (!swallow.current) return;
        swallow.current = false;
        e.preventDefault();
        e.stopPropagation();
      },
    },
  };
}
