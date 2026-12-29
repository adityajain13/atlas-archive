import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { api } from '../api';
import type { Recheck } from '../api/backend';
import { formatNumber } from '../lib/format';

// One fic that is built again is over before a line about it could be read.
const WORTH_SHOWING = 2;
const DONE_MS = 4000;
const HEIGHT = 32;

// A line under the header while the fics are checked again in the background, with a bar that fills on the header's edge.
// It has no button: the app can be used as usual, and it carries on after a restart.
export function RecheckStatus() {
  const [at, setAt] = useState<Recheck | null>(null);
  const [done, setDone] = useState(false);
  const running = useRef(false);

  useEffect(() => {
    let live = true;
    let off: (() => void) | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    void api
      .onRecheck((p) => {
        if (!live) return;
        if (p.total >= WORTH_SHOWING) {
          clearTimeout(timer);
          running.current = true;
          setDone(false);
          setAt(p);
        } else if (p.total === 0 && running.current) {
          running.current = false;
          setDone(true);
          timer = setTimeout(() => {
            setAt(null);
            setDone(false);
          }, DONE_MS);
        }
      })
      .then((f) => {
        if (live) off = f;
        else f();
      })
      .catch(() => {});
    return () => {
      live = false;
      clearTimeout(timer);
      off?.();
    };
  }, []);

  // What sticks under the header moves down with it.
  const shown = at !== null;
  useLayoutEffect(() => {
    if (!shown) return;
    const root = document.documentElement.style;
    root.setProperty('--strip', `${HEIGHT}px`);
    return () => void root.removeProperty('--strip');
  }, [shown]);

  if (!at) return null;
  return (
    <div className="recheck-in relative" style={{ height: HEIGHT }}>
      <div className="mx-auto max-w-[1440px] truncate px-6 text-sm leading-5 text-muted lg:px-10">
        {done ? (
          <span role="status">Every fic is rechecked.</span>
        ) : (
          <>
            <span className="text-mossLight">Rechecking your fics</span>{' '}
            <span className="tabular-nums">
              {formatNumber(at.done)} of {formatNumber(at.total)}
            </span>
            <span className="hidden sm:inline">. Review can still change until it is done.</span>
          </>
        )}
      </div>
      <div
        role="progressbar"
        aria-label="Rechecking your fics"
        aria-valuemin={0}
        aria-valuemax={at.total}
        aria-valuenow={done ? at.total : at.done}
        className="absolute inset-x-0 -bottom-px h-0.5 overflow-hidden"
      >
        <div
          className="h-full w-full origin-left bg-moss transition-transform duration-500 ease-out motion-reduce:transition-none"
          style={{ transform: `scaleX(${done ? 1 : at.done / at.total})` }}
        />
      </div>
    </div>
  );
}
