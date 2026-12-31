import { useEffect, useRef } from 'react';

// Listens to the backend for as long as the component is there. The listener is taken on a promise, so one that comes
// after the component is gone is let go at once. The newest `heard` is the one that is called.
export function useSubscription<T extends unknown[]>(subscribe: (cb: (...args: T) => void) => Promise<() => void>, heard: (...args: T) => void, on = true): void {
  const newest = useRef({ subscribe, heard });
  newest.current = { subscribe, heard };
  useEffect(() => {
    if (!on) return;
    let off: (() => void) | null = null;
    let gone = false;
    void newest.current.subscribe((...args) => newest.current.heard(...args)).then((stop) => {
      if (gone) stop();
      else off = stop;
    });
    return () => {
      gone = true;
      off?.();
    };
  }, [on]);
}
