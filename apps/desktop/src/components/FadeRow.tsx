import { useCallback, useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';

const FADE = 28;

// One line of things that scrolls sideways when they do not all fit. An edge fades while there is more past it.
export function FadeRow({ label, className = '', children }: { label: string; className?: string; children: ReactNode }) {
  const row = useRef<HTMLDivElement>(null);
  const [more, setMore] = useState({ left: false, right: false });
  const look = useCallback(() => {
    const el = row.current;
    if (!el) return;
    const left = el.scrollLeft > 1;
    const right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
    setMore((was) => (was.left === left && was.right === right ? was : { left, right }));
  }, []);

  // After every change of what is in it, and when the window changes.
  useEffect(look);
  useEffect(() => {
    const el = row.current;
    if (!el) return;
    // A mouse wheel turns the line sideways, and the page is left alone until the line is at its end. React's own wheel
    // handler cannot hold the page.
    const wheel = (e: WheelEvent) => {
      if (e.ctrlKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
      const was = el.scrollLeft;
      el.scrollLeft += e.deltaY;
      if (el.scrollLeft !== was) e.preventDefault();
    };
    el.addEventListener('wheel', wheel, { passive: false });
    window.addEventListener('resize', look);
    return () => {
      el.removeEventListener('wheel', wheel);
      window.removeEventListener('resize', look);
    };
  }, [look]);

  const mask = more.left || more.right ? `linear-gradient(to right, transparent, #000 ${more.left ? FADE : 0}px, #000 calc(100% - ${more.right ? FADE : 0}px), transparent)` : undefined;
  return (
    <div
      ref={row}
      role="group"
      aria-label={label}
      onScroll={look}
      // Which edges fade follows the scrolling, so it is set inline.
      style={{ maskImage: mask, WebkitMaskImage: mask } as CSSProperties}
      className={`no-bar flex min-w-0 items-center gap-2 overflow-x-auto overscroll-x-contain ${className}`}
    >
      {children}
    </div>
  );
}
