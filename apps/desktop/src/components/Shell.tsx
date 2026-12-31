import { useListen } from '../state/ListenContext';
import { ListenBar } from './ListenBar';
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Link, NavLink, useLocation, useNavigationType } from 'react-router-dom';
import { useImport } from '../state/ImportContext';
import { Logo } from './Logo';
import { FetchStatus } from './FetchStatus';
import { RecheckStatus } from './RecheckStatus';
import { useLibrary } from '../state/LibraryContext';
import { scrollMemory } from '../lib/scrollMemory';
import { AddFicsSheet } from './AddFicsSheet';
import { DropOverlay } from './DropOverlay';
import { btnSecondary } from './ui';
import { isFlying } from '../lib/motion';
import { Globe } from './Globe';
import { Shelves } from './Shelves';
import { WindowControls, showsWindowControls } from './WindowControls';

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
      <button type="button" onClick={openSheet} className="inline-flex min-h-11 items-center gap-2 whitespace-nowrap rounded-lg px-3 text-sm text-mossLight hover:underline lg:text-base">
        <Globe />
        Adding {progress.done.toLocaleString('en-US')} of {progress.total.toLocaleString('en-US')}
      </button>
    );
  }
  if (results) {
    return (
      <span className="inline-flex items-center gap-1">
        <button type="button" onClick={openSheet} className="inline-flex min-h-11 items-center whitespace-nowrap rounded-lg px-3 text-sm text-mossLight hover:underline lg:text-base">
          See results
        </button>
        <button type="button" onClick={dismissResults} className="inline-flex min-h-11 items-center rounded-lg px-2 text-sm text-muted hover:underline lg:text-base">
          Dismiss
        </button>
      </span>
    );
  }
  return null;
}

function GearIcon() {
  return (
    <svg width={20} height={20} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.6} aria-hidden="true">
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
    </svg>
  );
}

// The pages that fill a wide window: covers and the table of fics. The others are text and buttons, whose lines would
// grow too long to read.
const WIDE = new Set(['/library', '/all']);

// One page coming in. A page that opens with its cover flying in has that as its animation.
function Page({ wide, children }: { wide: boolean; children: ReactNode }) {
  const [cls] = useState(() => (isFlying() ? '' : 'page-enter'));
  return <div className={`${cls} ${wide ? '' : 'max-w-[1360px]'}`}>{children}</div>;
}

export function Shell({ children }: { children: ReactNode }) {
  useScrollMemory();
  const { reviewCount, typosCount, noFandomCount } = useLibrary();
  const { openSheet } = useImport();
  const listen = useListen();
  const { pathname } = useLocation();

  // Sync is one of the pages of Settings.
  const inSettings = pathname.startsWith('/settings') || pathname === '/sync' || pathname === '/stats';
  const desktop = showsWindowControls();
  // The window's own state drives the edge line: it is drawn only when the window is not maximised.
  const [maximised, setMaximised] = useState(false);
  // The Review number counts the notes, the typos and the fics with no fandom.
  const reviewTotal = reviewCount + typosCount + noFandomCount;
  const reviewLabel = reviewTotal > 0 ? `Review ${reviewTotal.toLocaleString('en-US')}` : 'Review';

  return (
    <div className="min-h-screen text-text">
      {/* The ground is the page's own, under the shelves. */}
      <Shelves />
      <a href="#main" className="sr-only focus:not-sr-only focus:absolute focus:left-4 focus:top-4 focus:z-50 focus:rounded-lg focus:bg-surface focus:px-4 focus:py-2">
        Skip to content
      </a>
      <header className={`sticky top-0 border-b border-line bg-ink ${desktop ? 'z-[60]' : 'z-30'}`} data-tauri-drag-region={desktop || undefined}>
        <div className="relative flex items-stretch" data-tauri-drag-region={desktop || undefined}>
          <div className={`mx-auto flex min-h-[44px] min-w-0 max-w-[2200px] flex-1 flex-wrap items-center gap-x-2 px-6 py-2 lg:flex-nowrap lg:gap-4 lg:px-10 ${desktop ? 'beside-controls' : ''}`} data-tauri-drag-region={desktop || undefined}>
            <span className="inline-flex min-h-11 shrink-0 cursor-default select-none items-center gap-2 text-lg font-semibold leading-none tracking-tight text-text lg:text-2xl xl:mr-2 xl:text-3xl" data-tauri-drag-region={desktop || undefined}>
              {/* The narrowest phones have no room for it. */}
              <Logo className="pointer-events-none hidden h-7 w-7 min-[376px]:block lg:h-9 lg:w-9 xl:h-10 xl:w-10" />
              Fanfiction Archive
            </span>
            <nav aria-label="Main" className="mr-auto hidden items-center gap-1 lg:flex">
              {NAV.map((item) => (
                <NavLink
                  key={item.to}
                  to={item.to}
                  className={({ isActive }) =>
                    `inline-flex min-h-11 items-center whitespace-nowrap rounded-lg px-3 text-base ${isActive ? 'text-mossLight' : 'text-muted hover:text-text'}`
                  }
                >
                  {item.to === '/review' ? reviewLabel : item.label}
                </NavLink>
              ))}
              <Link
                to="/settings"
                aria-current={inSettings ? 'page' : undefined}
                className={`inline-flex min-h-11 items-center whitespace-nowrap rounded-lg px-3 text-base ${inSettings ? 'text-mossLight' : 'text-muted hover:text-text'}`}
              >
                Settings
              </Link>
            </nav>
            {/* What the app is busy with. A phone's top line is full, so there it has a line of its own. */}
            <div className="order-last -mx-3 flex w-[calc(100%+1.5rem)] flex-wrap items-center empty:hidden lg:order-none lg:mx-0 lg:w-auto lg:shrink-0 lg:flex-nowrap lg:gap-2">
              <FetchStatus />
              <ImportStatus />
            </div>
            <div className="ml-auto flex shrink-0 items-center gap-2 whitespace-nowrap lg:ml-0" data-tauri-drag-region={desktop || undefined}>
              <button type="button" onClick={openSheet} className={btnSecondary}>
                Add fics
              </button>
              {/* The bottom bar of a phone has no room for a fifth word, so Settings is here. */}
              <Link
                to="/settings"
                aria-label="Settings"
                aria-current={inSettings ? 'page' : undefined}
                className={`-mr-3 flex h-11 w-11 items-center justify-center rounded-full lg:hidden ${inSettings ? 'text-mossLight' : 'text-muted'}`}
              >
                <GearIcon />
              </Link>
            </div>
          </div>
          {desktop && (
            <div className="absolute inset-y-0 right-0 flex">
              <WindowControls onMaximised={setMaximised} />
            </div>
          )}
        </div>
        <RecheckStatus />
      </header>

      <main id="main" className="mx-auto w-full max-w-[2200px] px-6 pb-28 pt-6 lg:px-10 lg:pb-16 lg:pt-10">
        <Page key={pathname} wide={WIDE.has(pathname)}>{children}</Page>
      </main>

      <nav aria-label="Main" className="no-callout fixed inset-x-0 bottom-0 z-30 border-t border-line bg-ink lg:hidden">
        {listen.on && (
          <div className="border-b border-line px-4 py-0.5">
            <ListenBar />
          </div>
        )}
        <ul className="mx-auto flex max-w-[480px] justify-around px-2 pb-[env(safe-area-inset-bottom)]">
          {NAV.map((item) => (
            <li key={item.to} className="flex-auto">
              <NavLink
                to={item.to}
                className={({ isActive }) =>
                  `flex min-h-11 items-center justify-center whitespace-nowrap rounded-lg px-1 text-sm ${isActive ? 'text-mossLight' : 'text-muted'}`
                }
              >
                {item.to === '/review' ? reviewLabel : item.label}
              </NavLink>
            </li>
          ))}
        </ul>
      </nav>

      {desktop && !maximised && <div className="pointer-events-none fixed inset-0 z-[70] border border-line" aria-hidden="true" />}
      <AddFicsSheet />
      <DropOverlay />
    </div>
  );
}
