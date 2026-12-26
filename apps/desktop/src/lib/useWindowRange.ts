import { useEffect, useState, type RefObject } from 'react';

// Rows drawn above and below the visible part, so a short scroll does not show a blank gap.
const OVERSCAN = 8;

// Which rows of a long list are near the screen. The list scrolls with the page, so the range is worked out from the
// window's scroll position and the list's top edge. Only these rows are rendered; the rest are spacer height.
export function useWindowRange(count: number, rowHeight: number, ref: RefObject<HTMLElement>): [number, number] {
  const [range, setRange] = useState<[number, number]>([0, 40]);

  useEffect(() => {
    let frame = 0;
    const update = () => {
      frame = 0;
      const el = ref.current;
      if (!el) return;
      const listTop = el.getBoundingClientRect().top + window.scrollY;
      const first = Math.floor((window.scrollY - listTop) / rowHeight) - OVERSCAN;
      const last = Math.ceil((window.scrollY + window.innerHeight - listTop) / rowHeight) + OVERSCAN;
      const start = Math.max(0, Math.min(first, count));
      const end = Math.max(start, Math.min(last, count));
      setRange((prev) => (prev[0] === start && prev[1] === end ? prev : [start, end]));
    };
    const onScroll = () => {
      if (!frame) frame = requestAnimationFrame(update);
    };
    update();
    window.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('resize', onScroll);
    return () => {
      if (frame) cancelAnimationFrame(frame);
      window.removeEventListener('scroll', onScroll);
      window.removeEventListener('resize', onScroll);
    };
  }, [count, rowHeight, ref]);

  return range;
}
