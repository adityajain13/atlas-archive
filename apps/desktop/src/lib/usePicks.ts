import { useCallback, useRef, useState, type MouseEvent } from 'react';

// Rows picked in a list to be answered together. `order` is the list as it is shown, for a run of rows with Shift.
export function usePicks<K>(order: () => K[]) {
  const [picked, setPicked] = useState<ReadonlySet<K>>(() => new Set());
  const from = useRef<K | null>(null);
  const list = useRef(order);
  list.current = order;

  const pick = useCallback((key: K, run = false) => {
    const keys = list.current();
    const a = run && from.current !== null ? keys.indexOf(from.current) : -1;
    const b = keys.indexOf(key);
    setPicked((prev) => {
      const next = new Set(prev);
      if (a >= 0 && b >= 0) keys.slice(Math.min(a, b), Math.max(a, b) + 1).forEach((k) => next.add(k));
      else if (!next.delete(key)) next.add(key);
      return next;
    });
    from.current = key;
  }, []);
  const clear = useCallback(() => {
    from.current = null;
    setPicked((prev) => (prev.size === 0 ? prev : new Set()));
  }, []);
  const set = useCallback((keys: Iterable<K>) => {
    from.current = null;
    setPicked(new Set(keys));
  }, []);
  return { picked, pick, clear, set };
}

// A press anywhere on a row picks it, but not on its buttons, and not when text was marked with the mouse.
export function rowPick(pick: (run: boolean) => void) {
  return {
    // Shift and a press would mark the text between.
    onMouseDown: (e: MouseEvent) => {
      if (e.shiftKey) e.preventDefault();
    },
    onClick: (e: MouseEvent) => {
      if ((e.target as Element).closest('button, a, input, textarea, label')) return;
      if (!e.shiftKey && window.getSelection()?.toString()) return;
      pick(e.shiftKey);
    },
  };
}
