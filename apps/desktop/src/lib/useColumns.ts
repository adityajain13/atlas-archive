import { useLayoutEffect, useState, type RefObject } from 'react';

// How many covers of a given minimum width fit a row, the same count a CSS auto-fill grid would make.
export function useColumns(ref: RefObject<HTMLElement>, minWidth: number, gap: number): number {
  const [cols, setCols] = useState(2);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => setCols(Math.max(1, Math.floor((el.clientWidth + gap) / (minWidth + gap))));
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [ref, minWidth, gap]);
  return cols;
}
