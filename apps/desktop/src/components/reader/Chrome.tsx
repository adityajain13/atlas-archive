// The bars of the reader. They use the theme's own colours, so they sit on the page and not on the app's dark bars.
import type { CSSProperties, ReactNode } from 'react';
import { WindowControls, showsWindowControls } from '../WindowControls';

const ICON = 'h-6 w-6';

function Icon({ children }: { children: ReactNode }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" className={ICON} fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      {children}
    </svg>
  );
}

const IconBack = () => (
  <Icon>
    <path d="M15 5l-7 7 7 7" />
  </Icon>
);
const IconSearch = () => (
  <Icon>
    <circle cx="11" cy="11" r="6" />
    <path d="M20 20l-4.2-4.2" />
  </Icon>
);
const IconBookmark = ({ filled }: { filled: boolean }) => (
  <svg aria-hidden="true" viewBox="0 0 24 24" className={ICON} fill={filled ? 'currentColor' : 'none'} stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round">
    <path d="M7 4h10v16l-5-3.5L7 20z" />
  </svg>
);
const IconContents = () => (
  <Icon>
    <path d="M5 6h14M5 12h14M5 18h9" />
  </Icon>
);
const IconText = () => (
  <svg aria-hidden="true" viewBox="0 0 24 24" className={ICON} fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
    <path d="M3 19l5-13 5 13M5.2 14h5.6M15 19l2.5-7 2.5 7M15.8 17h3.4" />
  </svg>
);

function barStyle(): CSSProperties {
  // The page's own colour, so on a phone the bar and the strip beside the camera are one piece.
  return { background: 'var(--r-bg)', color: 'var(--r-text)', borderColor: 'var(--r-muted)' };
}

function IconButton({
  label,
  onClick,
  pressed,
  children,
}: {
  label: string;
  onClick: () => void;
  pressed?: boolean;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      title={label}
      aria-pressed={pressed}
      className="inline-flex h-11 w-11 shrink-0 items-center justify-center rounded-lg font-sans"
      style={{ color: 'var(--r-text)', background: pressed ? 'var(--r-raised)' : 'transparent' }}
    >
      {children}
    </button>
  );
}

// The top edge of a loading or error screen: it drags the window and holds the window controls on PC.
export function TopStrip() {
  const desktop = showsWindowControls();
  return (
    <header className="reader-bar absolute inset-x-0 top-0 z-20 flex h-11 items-stretch justify-end border-b" style={barStyle()} data-tauri-drag-region={desktop || undefined}>
      {desktop && <WindowControls />}
    </header>
  );
}

export function TopBar({
  title,
  chapter,
  bookmarked,
  onBack,
  onSearch,
  onBookmark,
  onContents,
  onSettings,
  safeTop = 0,
}: {
  title: string;
  safeTop?: number;
  chapter: string;
  bookmarked: boolean;
  onBack: () => void;
  onSearch: () => void;
  onBookmark: () => void;
  onContents: () => void;
  onSettings: () => void;
}) {
  const desktop = showsWindowControls();
  return (
    <header className="reader-bar absolute inset-x-0 top-0 z-20 flex items-stretch gap-2 border-b pl-2 pr-0 py-1 font-sans" style={{ ...barStyle(), paddingTop: safeTop ? safeTop + 4 : undefined }} data-tauri-drag-region={desktop || undefined}>
      <div className="flex min-w-0 flex-1 items-center gap-2" data-tauri-drag-region={desktop || undefined}>
      <button type="button" onClick={onBack} aria-label="Back" title="Back" className="inline-flex min-h-11 shrink-0 items-center gap-1 rounded-lg px-2 text-sm lg:text-base" style={{ color: 'var(--r-text)' }}>
        <IconBack />
        <span className="sr-only lg:not-sr-only">Back</span>
      </button>
      <div className="min-w-0 flex-1 px-1" data-tauri-drag-region={desktop || undefined}>
        <p className="truncate text-sm font-semibold lg:text-base">{title}</p>
        <p className="truncate text-xs" style={{ color: 'var(--r-muted)' }}>
          {chapter}
        </p>
      </div>
      <IconButton label="Search" onClick={onSearch}>
        <IconSearch />
      </IconButton>
      <IconButton label={bookmarked ? 'Remove bookmark from this screen' : 'Bookmark this spot'} onClick={onBookmark} pressed={bookmarked}>
        <IconBookmark filled={bookmarked} />
      </IconButton>
      <IconButton label="Contents" onClick={onContents}>
        <IconContents />
      </IconButton>
      <IconButton label="Text settings" onClick={onSettings}>
        <IconText />
      </IconButton>
      </div>
      {desktop && <WindowControls />}
    </header>
  );
}

export function BottomBar({
  chapterNo,
  chapterCount,
  percent,
  left,
  pageText,
  share,
  total,
  onSlide,
  onPrev,
  onNext,
  onListen,
}: {
  chapterNo: number;
  chapterCount: number;
  percent: number;
  left: string;
  pageText: string | null;
  share: number;
  total: number;
  onSlide: (words: number) => void;
  onPrev: () => void;
  onNext: () => void;
  // Null where the app cannot read aloud.
  onListen: (() => void) | null;
}) {
  const btn = 'inline-flex min-h-11 items-center rounded-lg px-3 text-sm disabled:opacity-40 lg:text-base';
  return (
    <footer className="reader-bar absolute inset-x-0 bottom-0 z-20 border-t px-4 pb-3 pt-2 font-sans lg:px-8" style={barStyle()}>
      <input
        type="range"
        aria-label="Position in the fic, by words"
        min={0}
        max={Math.max(1, total)}
        step={1}
        value={Math.round(share * Math.max(1, total))}
        onChange={(e) => onSlide(Number(e.target.value))}
        className="w-full"
        style={{ accentColor: 'var(--r-link)' }}
      />
      <div className="mt-1 flex flex-wrap items-center justify-between gap-x-3 gap-y-1 text-sm lg:text-base">
        <span>
          Chapter {chapterNo} of {chapterCount}, {percent}%
        </span>
        <span className="text-xs lg:text-sm" style={{ color: 'var(--r-muted)' }}>
          {pageText ?? left}
        </span>
      </div>
      <div className="mt-1 flex items-center justify-between gap-2">
        {chapterNo > 1 ? (
          <button type="button" onClick={onPrev} className={btn} style={{ color: 'var(--r-text)' }}>
            Previous chapter
          </button>
        ) : (
          <span />
        )}
        {onListen && (
          <button type="button" onClick={onListen} className={btn} style={{ color: 'var(--r-link)' }}>
            Listen
          </button>
        )}
        {chapterNo < chapterCount ? (
          <button type="button" onClick={onNext} className={btn} style={{ color: 'var(--r-text)' }}>
            Next chapter
          </button>
        ) : (
          <span />
        )}
      </div>
    </footer>
  );
}

// With the bars away: a hair of a line along the bottom edge. Only to look at, so touches go through it.
export function ProgressLine({ share, label }: { share: number; label: string }) {
  const pct = Math.max(0, Math.min(100, share * 100));
  return (
    <div role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)} data-testid="progress-line" className="pointer-events-none absolute inset-x-0 bottom-0 z-10" style={{ height: 2 }}>
      <div style={{ height: '100%', width: `${pct}%`, background: 'var(--r-link)', opacity: 0.8 }} />
    </div>
  );
}

export function HitBar({ index, count, onPrev, onNext, onClose }: { index: number; count: number; onPrev: () => void; onNext: () => void; onClose: () => void }) {
  const btn = 'inline-flex min-h-11 items-center rounded-lg px-3 text-sm lg:text-base';
  return (
    <div role="region" aria-label="Search hits" className="reader-bar absolute inset-x-0 bottom-0 z-20 flex flex-wrap items-center justify-between gap-2 border-t px-4 py-2 font-sans" style={barStyle()}>
      <span className="text-sm lg:text-base">
        Hit {index + 1} of {count}
      </span>
      <div className="flex items-center gap-1">
        <button type="button" onClick={onPrev} className={btn} style={{ color: 'var(--r-text)' }}>
          Previous hit
        </button>
        <button type="button" onClick={onNext} className={btn} style={{ color: 'var(--r-text)' }}>
          Next hit
        </button>
        <button type="button" onClick={onClose} className={btn} style={{ color: 'var(--r-muted)' }}>
          Close
        </button>
      </div>
    </div>
  );
}
