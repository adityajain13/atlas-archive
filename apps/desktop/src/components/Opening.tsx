import { useEffect, useState } from 'react';
import { useLibrary } from '../state/LibraryContext';
import { Logo } from './Logo';

const FADE_MS = 280;

// Over the whole app until the library is open for the first time. It has the window's own colour, and its picture
// waits a moment, so a quick start shows no flash. On a PC the top bar stays over it, for the window's buttons.
export function Opening() {
  const { fics, error } = useLibrary();
  const open = fics !== null || error !== null;
  const [gone, setGone] = useState(false);
  useEffect(() => {
    if (!open) return;
    const t = setTimeout(() => setGone(true), FADE_MS);
    return () => clearTimeout(t);
  }, [open]);
  if (gone) return null;
  return (
    <div
      role={open ? undefined : 'status'}
      aria-hidden={open || undefined}
      className={`fixed inset-0 z-[55] flex flex-col items-center justify-center bg-ink px-6 text-center transition-opacity duration-300 ${open ? 'pointer-events-none opacity-0' : ''}`}
    >
      <div className="opening flex flex-col items-center">
        <Logo opening className="h-40 w-40 overflow-visible lg:h-48 lg:w-48" />
        <p className="mt-6 text-lg font-medium text-text">Opening your library</p>
        <p className="opening-long mt-1 text-sm text-muted lg:text-base">This can take a moment after an update.</p>
      </div>
    </div>
  );
}
