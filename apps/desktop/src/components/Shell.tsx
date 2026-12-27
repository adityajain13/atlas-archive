import { useEffect, useLayoutEffect, useRef, type ReactNode } from 'react';
import { Link, NavLink, useLocation, useNavigationType } from 'react-router-dom';
import { useImport } from '../state/ImportContext';
import { FetchStatus } from './FetchStatus';
import { useLibrary } from '../state/LibraryContext';
import { scrollMemory } from '../lib/scrollMemory';
import { AddFicsSheet } from './AddFicsSheet';
import { DropOverlay } from './DropOverlay';
import { btnSecondary } from './ui';
import { isAndroid } from '../lib/platform';

const NAV = [
  { to: '/library', label: 'Library' },
  { to: '/all', label: 'All fics' },
  { to: '/review', label: 'Review' },
  { to: '/fandoms', label: 'Fandoms' },
] as const;

// Remembers where each history entry was scrolled, and returns to the top on a new page.
function useScrollMemory() {
  const location = useLocation();
  const navType = useNavigationType();
  const keyRef = useRef(location.key);

  useLayoutEffect(() => {
    keyRef.current = location.key;
    if (navType !== 'POP') window.scrollTo(0, 0);
  }, [location.key, navType]);

  useEffect(() => {
    const onScroll = () => scrollMemory.set(keyRef.current, window.scrollY);
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => window.removeEventListener('scroll', onScroll);
  }, []);
}

// Shows the import while it runs or waits for its results, so a closed sheet is not lost.
function ImportStatus() {
  const { running, progress, results, openSheet, dismissResults, sheetOpen } = useImport();
  if (sheetOpen) return null;
  if (running && progress) {
    return (
      <button type="button" onClick={openSheet} className="inline-flex min-h-11 items-center rounded-lg px-3 text-sm text-mossLight hover:underline lg:text-base">
        Adding {progress.done.toLocaleString('en-US')} of {progress.total.toLocaleString('en-US')}
      </button>
    );
  }
  if (results) {
    return (
      <span className="inline-flex items-center gap-1">
        <button type="button" onClick={openSheet} className="inline-flex min-h-11 items-center rounded-lg px-3 text-sm text-mossLight hover:underline lg:text-base">
          Adding finished. See results
        </button>
        <button type="button" onClick={dismissResults} className="inline-flex min-h-11 items-center rounded-lg px-2 text-sm text-muted hover:underline lg:text-base">
          Dismiss
        </button>
      </span>
    );
  }
  return null;
}

export function Shell({ children }: { children: ReactNode }) {
  useScrollMemory();
  const { reviewCount } = useLibrary();
  const { openSheet } = useImport();

  const reviewLabel = reviewCount > 0 ? `Review ${reviewCount.toLocaleString('en-US')}` : 'Review';

  return (
    <div className="min-h-screen bg-ink text-text">
      <a href="#main" className="sr-only focus:not-sr-only focus:absolute focus:left-4 focus:top-4 focus:z-50 focus:rounded-lg focus:bg-surface focus:px-4 focus:py-2">
        Skip to content
      </a>
      <header className="sticky top-0 z-30 border-b border-line bg-ink">
        <div className="mx-auto flex max-w-[1440px] items-center gap-4 px-6 py-2 lg:px-10">
          <Link to="/library" className="inline-flex min-h-11 shrink-0 items-center text-base font-semibold tracking-tight text-text">
            Fanfiction Archive
          </Link>
          <nav aria-label="Main" className="hidden items-center gap-1 lg:flex">
            {NAV.map((item) => (
              <NavLink
                key={item.to}
                to={item.to}
                className={({ isActive }) =>
                  `inline-flex min-h-11 items-center rounded-lg px-3 text-base ${isActive ? 'text-mossLight' : 'text-muted hover:text-text'}`
                }
              >
                {item.to === '/review' ? reviewLabel : item.label}
              </NavLink>
            ))}
            {!isAndroid() && (
              <NavLink
                to="/sync"
                className={({ isActive }) =>
                  `inline-flex min-h-11 items-center rounded-lg px-3 text-base ${isActive ? 'text-mossLight' : 'text-muted hover:text-text'}`
                }
              >
                Sync
              </NavLink>
            )}
          </nav>
          <div className="ml-auto flex items-center gap-2">
            <FetchStatus />
            <ImportStatus />
            <button type="button" onClick={openSheet} className={btnSecondary}>
              Add fics
            </button>
          </div>
        </div>
      </header>

      <main id="main" className="mx-auto w-full max-w-[1440px] px-6 pb-28 pt-6 lg:px-10 lg:pb-16 lg:pt-10">
        {children}
      </main>

      <nav aria-label="Main" className="no-callout fixed inset-x-0 bottom-0 z-30 border-t border-line bg-ink lg:hidden">
        <ul className="mx-auto flex max-w-[480px] justify-around px-2 pb-[env(safe-area-inset-bottom)]">
          {NAV.map((item) => (
            <li key={item.to} className="flex-1">
              <NavLink
                to={item.to}
                className={({ isActive }) =>
                  `flex min-h-11 items-center justify-center rounded-lg px-1 text-sm ${isActive ? 'text-mossLight' : 'text-muted'}`
                }
              >
                {item.to === '/review' ? reviewLabel : item.label}
              </NavLink>
            </li>
          ))}
        </ul>
      </nav>

      <AddFicsSheet />
      <DropOverlay />
    </div>
  );
}
