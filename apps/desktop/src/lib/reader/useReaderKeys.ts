import { useEffect, useRef, type RefObject } from 'react';
import type { SurfaceHandle } from '../../components/reader/Surface';

interface Actions {
  surface: RefObject<SurfaceHandle>;
  // The chapter on the screen.
  chapter: number;
  panelOpen: boolean;
  showBars: () => void;
  openPanel: (p: 'contents' | 'search') => void;
  toggleBookmark: () => void;
  // The text one step larger or smaller.
  resize: (step: 1 | -1) => void;
}

// The reader's keys. Ignored while typing and while a panel is open (the panel takes Escape and Tab).
export function useReaderKeys(ready: boolean, actions: Actions) {
  const newest = useRef(actions);
  newest.current = actions;
  useEffect(() => {
    if (!ready) return;
    const listener = (e: KeyboardEvent) => onKey(e, newest.current);
    window.addEventListener('keydown', listener);
    return () => window.removeEventListener('keydown', listener);
  }, [ready]);
}

function onKey(e: KeyboardEvent, { surface, chapter, panelOpen, showBars, openPanel, toggleBookmark, resize }: Actions) {
  const t = e.target as HTMLElement;
  if (t.closest?.('input, textarea, select, [contenteditable="true"]')) return;
  if (panelOpen) return;
  if (e.ctrlKey || e.metaKey) {
    if (e.key.toLowerCase() === 'f') {
      e.preventDefault();
      openPanel('search');
    }
    return;
  }
  if (e.altKey) return;
  switch (e.key) {
    case 'Escape':
      showBars();
      break;
    case 'ArrowRight':
    case 'ArrowDown':
      e.preventDefault();
      surface.current?.step(1);
      break;
    case 'ArrowLeft':
    case 'ArrowUp':
      e.preventDefault();
      surface.current?.step(-1);
      break;
    case 'PageDown':
      e.preventDefault();
      surface.current?.turn(1);
      break;
    case 'PageUp':
      e.preventDefault();
      surface.current?.turn(-1);
      break;
    case ' ':
      if (t.closest?.('button, a')) return;
      e.preventDefault();
      surface.current?.turn(e.shiftKey ? -1 : 1);
      break;
    case 'Home':
      e.preventDefault();
      surface.current?.goChapter(chapter, 'start');
      break;
    case 'End':
      e.preventDefault();
      surface.current?.goChapter(chapter, 'end');
      break;
    case '/':
      e.preventDefault();
      openPanel('search');
      break;
    case 'b':
    case 'B':
      toggleBookmark();
      break;
    case 'c':
    case 'C':
      openPanel('contents');
      break;
    case '+':
    case '=':
      resize(1);
      break;
    case '-':
      resize(-1);
      break;
    default:
      break;
  }
}
