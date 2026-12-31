import { useCallback, useMemo, useRef, useState } from 'react';
import { holdHeight, holdRow, leave, onScreen, sweep, type Side } from './motion';

// Rows answered together leave one after the other, a screenful at a time, each screenful quicker than the last. A long
// list does not hold the person up: after this long, what is left goes at once.
const STEPS = [110, 85, 65, 50, 40];
const LONGEST_MS = 2400;

interface Going {
  key: string;
  side: Side;
  // A line is drawn through the text of a part that is cut.
  strike?: boolean;
}

interface List {
  // The rows that are drawn, by their keys.
  rows: () => ReadonlyMap<string, HTMLElement>;
  drop: (keys: ReadonlySet<string>) => void;
  read: () => unknown;
}

// Takes answered rows out of a list with the sweep. The list is not to be replaced meanwhile, as that would take the
// rows that have not had their turn: a reading asks `holds` first, and is done again at the end when it was held.
export function useSweep(list: List) {
  const newest = useRef(list);
  newest.current = list;
  // The sweep that is on, by its number, and 0 for none.
  const turn = useRef(0);
  const count = useRef(0);
  const left = useRef(new Set<string>());
  const held = useRef(false);
  const letGo = useRef<(() => void) | null>(null);
  const [on, setOn] = useState(false);

  const holds = useCallback(() => {
    if (turn.current) held.current = true;
    return turn.current > 0;
  }, []);

  const end = useCallback(() => {
    turn.current = 0;
    left.current = new Set();
    setOn(false);
    // After the list is drawn without its rows.
    requestAnimationFrame(() => {
      if (turn.current) return;
      letGo.current?.();
      letGo.current = null;
    });
    const again = held.current;
    held.current = false;
    return again;
  }, []);

  // For an answer that is taken back or refused. The caller reads the list again.
  const stop = useCallback(() => void end(), [end]);

  // `first` is what changes on the page before the rows go, such as the line that says what was done. `stand` goes in
  // place of rows that are out of sight: the closed fold they are in. Resolves with false when it was stopped.
  const run = useCallback(
    async (going: Going[], first: () => void, stand: HTMLElement | null = null): Promise<boolean> => {
      // One still going has had its answer: its rows make room at once.
      if (turn.current) newest.current.drop(left.current);
      count.current += 1;
      const mine = count.current;
      turn.current = mine;
      left.current = new Set(going.map((g) => g.key));
      letGo.current ??= holdHeight();
      const drawn = newest.current.rows();
      const top = going.map((g) => drawn.get(g.key)).find(onScreen) ?? stand;
      holdRow(top, () => {
        setOn(true);
        first();
      });
      const start = performance.now();
      for (let n = 0; turn.current === mine && performance.now() - start < LONGEST_MS; n += 1) {
        const rows = newest.current.rows();
        const seen = going.filter((g) => left.current.has(g.key)).flatMap((g) => {
          const row = rows.get(g.key);
          return onScreen(row) ? [{ row, side: g.side, strike: g.strike ? row.querySelector('[data-note]') : null, key: g.key }] : [];
        });
        if (seen.length === 0) {
          if (n === 0 && onScreen(stand)) leave(stand, going[0].side, () => newest.current.drop(left.current));
          break;
        }
        await sweep(seen, STEPS[Math.min(n, STEPS.length - 1)], () => {
          for (const s of seen) left.current.delete(s.key);
          newest.current.drop(new Set(seen.map((s) => s.key)));
        });
      }
      if (turn.current !== mine) return false;
      newest.current.drop(left.current);
      if (end()) void newest.current.read();
      return true;
    },
    [end],
  );

  return useMemo(() => ({ on, holds, stop, run }), [on, holds, stop, run]);
}
