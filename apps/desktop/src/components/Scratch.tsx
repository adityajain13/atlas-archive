import { useEffect, useRef, useState } from 'react';

// Strokes of a pen over a word. One word always gets the same stroke.
const STROKES = [
  'M1 12 C14 7 24 15 38 10 S62 7 74 12 S92 9 99 8',
  'M1 9 C18 13 30 7 46 11 S70 14 82 9 L97 11 C80 15 55 12 30 15',
  'M2 13 L22 8 L36 14 L52 7 L68 14 L82 7 L98 12',
];

function strokeFor(word: string): string {
  let n = 0;
  for (const c of word) n = (n * 31 + c.charCodeAt(0)) % 9973;
  return STROKES[n % STROKES.length];
}

// True once the element has been on screen, so that a stroke is drawn when it can be seen.
function useSeen<T extends Element>() {
  const ref = useRef<T>(null);
  const [seen, setSeen] = useState(typeof IntersectionObserver === 'undefined');
  useEffect(() => {
    if (seen || !ref.current) return;
    const io = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) setSeen(true);
    });
    io.observe(ref.current);
    return () => io.disconnect();
  }, [seen]);
  return [ref, seen] as const;
}

// The old words scratched out, and the new ones after them. Either side can be empty: a word put in or taken out.
export function Scratch({ old, next }: { old: string; next: string }) {
  const [ref, seen] = useSeen<HTMLSpanElement>();
  return (
    <span ref={ref} className={seen ? 'scratch scratch-on' : 'scratch'}>
      {old && (
        <del className="scratch-old">
          {old}
          <span className="pen" aria-hidden="true">
            <svg viewBox="0 0 100 20" preserveAspectRatio="none">
              <path d={strokeFor(old)} vectorEffect="non-scaling-stroke" />
            </svg>
          </span>
        </del>
      )}
      {old && next && ' '}
      {next && <ins className="scratch-new">{next}</ins>}
    </span>
  );
}
