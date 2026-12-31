import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { plural } from '../../lib/format';
import type { Selected } from './Surface';

interface Props {
  picked: Selected;
  onDelete(): void;
  onCopy(): void;
  onClose(): void;
}

const ITEM = 'flex min-h-11 w-full items-center gap-6 whitespace-nowrap rounded-md px-3 text-left text-sm';

export const wordsIn = (text: string) => text.split(/\s+/).filter(Boolean).length;

// The menu of a right click on selected text, at the mouse. A press elsewhere, a scroll or Escape shuts it.
export function SelectionMenu({ picked, onDelete, onCopy, onClose }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ left: picked.x, top: picked.y });
  const close = useRef(onClose);
  close.current = onClose;

  // Kept inside the window.
  useLayoutEffect(() => {
    const r = box.current?.getBoundingClientRect();
    if (r) setAt({ left: Math.max(8, Math.min(picked.x, window.innerWidth - r.width - 8)), top: Math.max(8, Math.min(picked.y, window.innerHeight - r.height - 8)) });
    box.current?.querySelector('button')?.focus({ preventScroll: true });
  }, [picked]);

  useEffect(() => {
    const away = (e: Event) => {
      if (!box.current?.contains(e.target as Node)) close.current();
    };
    // Before the reader's own keys, which would turn the page.
    const key = (e: KeyboardEvent) => {
      const items = [...(box.current?.querySelectorAll('button') ?? [])];
      const i = items.indexOf(document.activeElement as HTMLButtonElement);
      if (e.key === 'Escape' || e.key === 'Tab') close.current();
      else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') items[(i + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length]?.focus();
      else if (e.key !== 'Enter' && e.key !== ' ') return;
      else {
        e.stopPropagation();
        return;
      }
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener('pointerdown', away, true);
    window.addEventListener('scroll', away, true);
    window.addEventListener('wheel', away, true);
    window.addEventListener('blur', away);
    window.addEventListener('keydown', key, true);
    return () => {
      window.removeEventListener('pointerdown', away, true);
      window.removeEventListener('scroll', away, true);
      window.removeEventListener('wheel', away, true);
      window.removeEventListener('blur', away);
      window.removeEventListener('keydown', key, true);
    };
  }, []);

  return (
    <div
      ref={box}
      role="menu"
      aria-label="Selected text"
      onContextMenu={(e) => e.preventDefault()}
      className="reader-bar fixed z-50 min-w-[11rem] rounded-lg border p-1 font-sans shadow-xl"
      // The place is the mouse's, and the colours are the theme's.
      style={{ ...at, background: 'var(--r-raised)', borderColor: 'var(--r-muted)', color: 'var(--r-text)' }}
    >
      <button type="button" role="menuitem" onClick={onDelete} className={`${ITEM} selection-item`}>
        Delete {plural(wordsIn(picked.text), 'word', 'words')}
      </button>
      <button type="button" role="menuitem" onClick={onCopy} className={`${ITEM} selection-item`}>
        Copy
      </button>
    </div>
  );
}
