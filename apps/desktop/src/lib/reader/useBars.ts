import { useCallback, useEffect, useRef, useState } from 'react';
import type { Move } from '../../components/reader/Surface';

const FIRST_MS = 3000;
// The scroll that settles after a jump can land well after the move; it is not the person scrolling.
const JUMP_QUIET_MS = 1200;
const FINE_POINTER = '(pointer: fine)';

// The bars over the text. They show at first for a few seconds, then wait for a tap, and go when the person reads on.
export function useBars(ready: boolean) {
  const [barsOn, setBarsOn] = useState(true);
  // A tap or a move ends the wait of the first seconds.
  const touched = useRef(false);
  const jumpUntil = useRef(0);

  useEffect(() => {
    if (!ready) return;
    const t = setTimeout(() => {
      if (!touched.current) setBarsOn(false);
    }, FIRST_MS);
    return () => clearTimeout(t);
  }, [ready]);

  // They come back when the mouse reaches the top edge of a PC window.
  useEffect(() => {
    if (!ready || !window.matchMedia(FINE_POINTER).matches) return;
    const onMouse = (e: MouseEvent) => {
      if (e.clientY < 24) {
        touched.current = true;
        setBarsOn(true);
      }
    };
    window.addEventListener('mousemove', onMouse);
    return () => window.removeEventListener('mousemove', onMouse);
  }, [ready]);

  const showBars = useCallback(() => setBarsOn(true), []);
  // The bars stay as they are, whatever the first seconds would do.
  const keepBars = useCallback(() => {
    touched.current = true;
  }, []);
  const barsJump = useCallback(() => {
    touched.current = true;
    jumpUntil.current = Date.now() + JUMP_QUIET_MS;
  }, []);
  const barsMoved = useCallback((m: Move, panelOpen: boolean) => {
    if (!m.user) return;
    touched.current = true;
    if (!m.restore && !panelOpen && Date.now() >= jumpUntil.current) setBarsOn(false);
  }, []);
  const onTap = useCallback((zone: 'any' | 'left' | 'right' | 'middle') => {
    if (zone === 'left' || zone === 'right') return;
    touched.current = true;
    setBarsOn((v) => !v);
  }, []);

  return { barsOn, showBars, keepBars, barsJump, barsMoved, onTap };
}
