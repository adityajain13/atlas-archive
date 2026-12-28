// The reader for one fic: opens it, keeps the place, and runs the bars, the panels and the keys around the text.
// The logic that can be tested alone lives in lib/reader; the text is in components/reader/Surface.
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { Link, useLocation, useNavigate, useParams } from 'react-router-dom';
import { api } from '../api';
import type { Bookmark, FicDetail, FontRow, ReaderBook, ReadingStatus, SearchHit, Spot, SpotPlace } from '../api/types';
import { BottomBar, HitBar, ProgressLine, TopBar, TopStrip } from '../components/reader/Chrome';
import { ContentsPanel, SearchPanel, SettingsPanel } from '../components/reader/Panels';
import { FixSheet } from '../components/reader/FixSheet';
import { Surface, type Hit, type Move, type SurfaceHandle } from '../components/reader/Surface';
import '../components/reader/reader.css';
import { useSync } from '../state/SyncContext';
import { useIsDesktop } from '../lib/useIsDesktop';
import { errorText } from '../lib/errors';
import { loadOwnFont, ownFamily } from '../lib/reader/fonts';
import { createSaver, type Place, type Saver } from '../lib/reader/saver';
import { fontFamily, loadSettings, saveSettings, SIZE_MAX, SIZE_MIN, SPREAD_MIN_WIDTH, type ReaderSettings } from '../lib/reader/settings';
import { leftText, offsetsOf, percentOf, placeAtShare, compareSpots, shareAt, spotOnScreen } from '../lib/reader/progress';
import { themeOf } from '../lib/reader/themes';
import { btnPrimary } from '../components/ui';

const SEARCH_WAIT_MS = 250;
const BARS_FIRST_MS = 3000;
const JUMP_QUIET_MS = 1200;
const SYNC_EVERY_MS = 120_000;
const BOOKMARK_UNDO_MS = 5000;
const OTHER_UNDO_MS = 6000;
const NOTICE_MS = 4000;
const FINE_POINTER = '(pointer: fine)';

type Panel = 'contents' | 'search' | 'settings';

function sortBookmarks(list: Bookmark[]): Bookmark[] {
  return [...list].sort((a, b) => compareSpots(a.spot, b.spot) || a.created_at.localeCompare(b.created_at));
}

function sameSpot(a: Spot, b: Spot): boolean {
  return a.chapter === b.chapter && a.block === b.block && a.char === b.char;
}

function useWindowWidth(): number {
  const [w, setW] = useState(() => (typeof window === 'undefined' ? 0 : window.innerWidth));
  useEffect(() => {
    const onResize = () => setW(window.innerWidth);
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);
  return w;
}

// The reader route. Keyed by fic, so opening another fic starts with fresh state.
export function Reader() {
  const { id } = useParams();
  return <ReaderFor key={id} id={Number(id)} />;
}

function ReaderFor({ id }: { id: number }) {
  const navigate = useNavigate();
  const location = useLocation();
  const wide = useIsDesktop();
  const width = useWindowWidth();
  const sync = useSync();
  const syncSoonRef = useRef(sync.syncSoon);
  syncSoonRef.current = sync.syncSoon;

  const [settings, setSettingsState] = useState<ReaderSettings>(() => loadSettings(wide));
  const settingsRef = useRef(settings);
  const [state, setState] = useState<'loading' | 'ready' | 'missing'>('loading');
  const [book, setBook] = useState<ReaderBook | null>(null);
  const [ongoing, setOngoing] = useState(false);
  const [fonts, setFonts] = useState<FontRow[]>([]);
  const [fontOk, setFontOk] = useState<Set<string>>(new Set());
  const [fontProblems, setFontProblems] = useState<string[]>([]);
  const [barsOn, setBarsOn] = useState(true);
  const [panel, setPanel] = useState<Panel | null>(null);
  // The word held for the fix sheet ("Fix this line"), or null when it is shut.
  const [fixAt, setFixAt] = useState<SpotPlace | null>(null);
  const panelRef = useRef<Panel | null>(null);
  panelRef.current = panel;
  const [contentsTab, setContentsTab] = useState<'chapters' | 'bookmarks'>('chapters');
  const [last, setLast] = useState<Move | null>(null);
  const lastRef = useRef<Move | null>(null);
  const [bookmarks, setBookmarks] = useState<Bookmark[]>([]);
  const [removedMark, setRemovedMark] = useState<Bookmark | null>(null);
  const removeTimer = useRef<{ mark: Bookmark; timer: ReturnType<typeof setTimeout> } | null>(null);
  const [hit, setHit] = useState<Hit | null>(null);
  const [hitList, setHitList] = useState<{ hits: SearchHit[]; index: number } | null>(null);
  const [query, setQuery] = useState('');
  const [searchHits, setSearchHits] = useState<SearchHit[]>([]);
  const [searchMore, setSearchMore] = useState(false);
  const [searchBusy, setSearchBusy] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const searchSeq = useRef(0);
  const searchTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [notice, setNotice] = useState<{ text: string; undo?: () => void } | null>(null);
  const noticeTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [other, setOther] = useState<{ name: string; spot: Spot; pct: number; at: number } | null>(null);
  const [justRead, setJustRead] = useState(false);
  const statusRef = useRef<ReadingStatus | null>(null);
  const knownStamp = useRef(0);
  const movedRef = useRef(false);
  const firstOpen = useRef(false);
  const shortTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => () => {
    if (shortTimer.current) clearTimeout(shortTimer.current);
  }, []);
  const surface = useRef<SurfaceHandle>(null);
  const saverRef = useRef<Saver | null>(null);
  const keyRef = useRef<(e: KeyboardEvent) => void>(() => {});

  const surfaceReady = state === 'ready';

  // The saver is made on first use: the text restores the place before the effects of this screen run.
  const ensureSaver = useCallback((): Saver => {
    if (!saverRef.current) {
      saverRef.current = createSaver((p: Place) => {
        api
          .readerSaveSpot(id, p.spot, p.atEnd)
          .then(() => {
            knownStamp.current = Date.now();
            if (p.atEnd && statusRef.current !== 'read') {
              statusRef.current = 'read';
              setJustRead(true);
            }
          })
          .catch(() => {});
      });
    }
    return saverRef.current;
  }, [id]);

  const showNotice = useCallback((text: string, undo?: () => void, ms = NOTICE_MS) => {
    if (noticeTimer.current) clearTimeout(noticeTimer.current);
    setNotice({ text, undo });
    noticeTimer.current = setTimeout(() => setNotice(null), ms);
  }, []);

  // Opening the fic. A fic opened for the first time becomes Reading on the library's side.
  useEffect(() => {
    let live = true;
    Promise.all([api.readerOpen(id), api.getFic(id).catch((): FicDetail | null => null)])
      .then(([b, detail]) => {
        if (!live) return;
        setBook(b);
        setBookmarks(sortBookmarks(b.bookmarks));
        knownStamp.current = b.spot_at;
        firstOpen.current = !b.spot;
        statusRef.current = b.reading_status;
        setOngoing(detail?.fic_status === 'ongoing');
        setState('ready');
        if (b.spot_device && b.spot) showNotice(`Went to where you were on ${b.spot_device}`);
      })
      .catch(() => {
        if (live) setState('missing');
      });
    return () => {
      live = false;
    };
  }, [id, showNotice]);

  // The bars show at first for a few seconds, then wait for a tap. A tap or a move before that ends the wait.
  const barsTouched = useRef(false);
  const jumpUntil = useRef(0);
  useEffect(() => {
    if (!surfaceReady) return;
    const t = setTimeout(() => {
      if (!barsTouched.current) setBarsOn(false);
    }, BARS_FIRST_MS);
    return () => clearTimeout(t);
  }, [surfaceReady]);

  // Fonts the person added. A font that fails to load falls back to Bitter with a notice.
  useEffect(() => {
    let live = true;
    api
      .fontsList()
      .then(async (list) => {
        if (!live) return;
        setFonts(list);
        const ok = new Set<string>();
        const bad: string[] = [];
        for (const f of list) {
          if (await loadOwnFont(f.id, api.assetUrl(f.path))) ok.add(f.id);
          else bad.push(f.name);
        }
        if (!live) return;
        setFontOk(ok);
        setFontProblems(bad.map((name) => `${name} could not be loaded. The text uses Bitter.`));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);

  // The phone keeps the screen on and colours its bars to the theme while reading.
  useEffect(() => {
    window.AtlasAndroid?.reading?.(true, settings.theme);
  }, [settings.theme]);
  useEffect(() => {
    return () => window.AtlasAndroid?.reading?.(false, 'app');
  }, []);
  const [safeTop, setSafeTop] = useState(0);
  useEffect(() => {
    const read = () => setSafeTop(window.AtlasAndroid?.topInset?.() ?? 0);
    read();
    window.addEventListener('atlas-inset', read);
    return () => window.removeEventListener('atlas-inset', read);
  }, []);

  // Saves the place when the page is left or hidden, and asks the sync to run soon on the phone.
  useEffect(() => {
    if (!surfaceReady) return;
    const saver = ensureSaver();
    if (book && !book.spot) saver.restored(null);
    const flush = () => {
      saver.flush();
      syncSoonRef.current();
    };
    const onVisible = () => {
      if (document.visibilityState === 'hidden') flush();
    };
    const every = setInterval(() => syncSoonRef.current(), SYNC_EVERY_MS);
    document.addEventListener('visibilitychange', onVisible);
    window.addEventListener('pagehide', flush);
    return () => {
      clearInterval(every);
      document.removeEventListener('visibilitychange', onVisible);
      window.removeEventListener('pagehide', flush);
      saver.stop();
      saverRef.current = null;
      syncSoonRef.current();
    };
    // The saver belongs to this fic; book is read once, when the fic is ready.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [surfaceReady, ensureSaver]);

  // Another device moved the place while this one is open. Quiet when this one has not moved; otherwise it asks.
  const checkOther = useCallback(async () => {
    const b = await api.readerOpen(id).catch(() => null);
    if (!b || !b.spot || !b.spot_device || b.spot_at <= knownStamp.current) return;
    const here = lastRef.current?.place.spot ?? null;
    if (here && sameSpot(here, b.spot)) {
      knownStamp.current = b.spot_at;
      return;
    }
    const name = b.spot_device;
    const pct = percentOf(shareAt(offsetsOf(b.chapters.map((c) => c.words)), b.spot.chapter, 0), false);
    if (!movedRef.current) {
      knownStamp.current = b.spot_at;
      surface.current?.goTo(b.spot);
      const back = here;
      showNotice(`Went to where you were on ${name}`, back ? () => surface.current?.goTo(back) : undefined, OTHER_UNDO_MS);
      return;
    }
    setOther({ name, spot: b.spot, pct, at: b.spot_at });
  }, [id, showNotice]);

  useEffect(() => {
    if (!surfaceReady) return;
    let off: (() => void) | null = null;
    let live = true;
    void api.onLibraryChanged(() => void checkOther()).then((u) => {
      if (live) off = u;
      else u();
    });
    return () => {
      live = false;
      off?.();
    };
  }, [surfaceReady, checkOther]);

  const onMove = useCallback(
    (m: Move) => {
      lastRef.current = m;
      setLast(m);
      const saver = ensureSaver();
      if (m.user) {
        if (shortTimer.current) {
          clearTimeout(shortTimer.current);
          shortTimer.current = null;
          // The place of a story on one screen stays the same however it is moved, so it still has to be saved once.
          saver.restored(null);
          if (m.restore) saver.moved(m.place);
        }
        movedRef.current = true;
        barsTouched.current = true;
      }
      if (m.restore && !m.user) {
        saver.restored(m.place);
        // A story that is all on the first screen has nothing to scroll. A few seconds with it is reading it.
        if (shortTimer.current) clearTimeout(shortTimer.current);
        if (m.place.atEnd && firstOpen.current) {
          shortTimer.current = setTimeout(() => {
            shortTimer.current = null;
            saver.restored(null);
            saver.moved(m.place);
          }, 5000);
        }
      }
      if (m.restore && m.user) {
        // A jump the person asked for is new: the place is saved, not taken as the one on screen.
        saver.restored(null);
        saver.moved(m.place);
      } else if (m.user && !m.restore) saver.moved(m.place);
      const afterJump = Date.now() < jumpUntil.current;
      if (m.user && !m.restore && panelRef.current === null && !afterJump) setBarsOn(false);
    },
    [ensureSaver],
  );

  const onTap = useCallback((zone: 'any' | 'left' | 'right' | 'middle') => {
    if (zone === 'left' || zone === 'right') return;
    barsTouched.current = true;
    setBarsOn((v) => !v);
  }, []);

  const onSurfaceNotice = useCallback((text: string) => showNotice(text), [showNotice]);

  // Settings: applied at once, kept per device, and the place stays where it was.
  const change = useCallback((patch: Partial<ReaderSettings>) => {
    const next = { ...settingsRef.current, ...patch };
    settingsRef.current = next;
    setSettingsState(next);
    saveSettings(next);
  }, []);

  // Bookmarks. A removed one can be put back for a few seconds before it goes.
  const finishRemove = useCallback(() => {
    const pending = removeTimer.current;
    if (!pending) return;
    clearTimeout(pending.timer);
    removeTimer.current = null;
    setRemovedMark(null);
    api.bookmarkRemove(id, pending.mark.id).catch(() => {});
  }, [id]);
  useEffect(() => () => finishRemove(), [finishRemove]);

  const here = last?.place.spot ?? null;
  const onScreen = (b: Bookmark) => !!last && spotOnScreen(b.spot, last.first, last.last);
  const bookmarkHere = bookmarks.find(onScreen) ?? null;

  const toggleBookmark = async () => {
    if (!last || !here) return;
    if (bookmarkHere) {
      setBookmarks((list) => list.filter((b) => b.id !== bookmarkHere.id));
      await api.bookmarkRemove(id, bookmarkHere.id).catch(() => {});
      showNotice('Bookmark removed.');
      return;
    }
    try {
      const mark = await api.bookmarkAdd(id, here, null);
      setBookmarks((list) => sortBookmarks([...list, mark]));
      showNotice('Bookmarked this spot.');
    } catch (e) {
      showNotice(errorText(e, 'The bookmark could not be saved. Try again.'));
    }
  };

  const removeBookmark = (bid: string) => {
    const mark = bookmarks.find((b) => b.id === bid);
    if (!mark) return;
    finishRemove();
    setBookmarks((list) => list.filter((b) => b.id !== bid));
    setRemovedMark(mark);
    const timer = setTimeout(() => finishRemove(), BOOKMARK_UNDO_MS);
    removeTimer.current = { mark, timer };
  };
  const undoRemove = () => {
    const pending = removeTimer.current;
    if (!pending) return;
    clearTimeout(pending.timer);
    removeTimer.current = null;
    setRemovedMark(null);
    setBookmarks((list) => sortBookmarks([...list, pending.mark]));
  };
  const editNote = async (bid: string, note: string | null) => {
    try {
      await api.bookmarkUpdate(id, bid, note);
      setBookmarks((list) => list.map((b) => (b.id === bid ? { ...b, note } : b)));
    } catch (e) {
      showNotice(errorText(e, 'The note could not be saved. Try again.'));
    }
  };

  // Search: 250 ms after typing stops, and an answer to an old query is dropped.
  const onQuery = (q: string) => {
    setQuery(q);
    if (searchTimer.current) clearTimeout(searchTimer.current);
    const seq = ++searchSeq.current;
    setSearchError(null);
    if (q.trim() === '') {
      setSearchHits([]);
      setSearchMore(false);
      setSearchBusy(false);
      return;
    }
    setSearchBusy(true);
    searchTimer.current = setTimeout(() => {
      api
        .readerSearch(id, q)
        .then((r) => {
          if (seq !== searchSeq.current) return;
          setSearchHits(r.hits);
          setSearchMore(r.more);
        })
        .catch((e: unknown) => {
          if (seq === searchSeq.current) setSearchError(errorText(e, 'The search did not work. Try again.'));
        })
        .finally(() => {
          if (seq === searchSeq.current) setSearchBusy(false);
        });
    }, SEARCH_WAIT_MS);
  };

  const goHit = (hits: SearchHit[], index: number) => {
    const h = hits[index];
    if (!h) return;
    const spot = { chapter: h.chapter, block: h.block, char: h.char, text: '' };
    // The scroll that settles after a jump can land well after the move; it is not the person scrolling.
    jumpUntil.current = Date.now() + JUMP_QUIET_MS;
    barsTouched.current = true;
    setHitList({ hits, index });
    setHit({ spot, len: h.len });
    surface.current?.goTo(spot, true);
  };
  const pickHit = (index: number) => {
    goHit(searchHits, index);
    setPanel(null);
  };
  const closeHits = () => {
    setHit(null);
    setHitList(null);
  };

  const openPanel = (p: Panel) => {
    // A panel the person opened is their choice: the first-open timer must not hide the bars under it.
    barsTouched.current = true;
    if (p === 'contents') setContentsTab('chapters');
    setPanel(p);
  };

  const back = () => {
    if (location.key !== 'default') navigate(-1);
    else navigate('/library');
  };

  // Keys. Ignored while typing and while a panel is open (the panel takes Escape and Tab).
  const onKey = (e: KeyboardEvent) => {
    const t = e.target as HTMLElement;
    if (t.closest?.('input, textarea, select, [contenteditable="true"]')) return;
    if (panelRef.current) return;
    if (e.ctrlKey || e.metaKey) {
      if (e.key.toLowerCase() === 'f') {
        e.preventDefault();
        openPanel('search');
      }
      return;
    }
    if (e.altKey) return;
    const cur = here?.chapter ?? book?.spot?.chapter ?? 0;
    const sizeStep = (d: number) => {
      const size = Math.min(SIZE_MAX, Math.max(SIZE_MIN, settingsRef.current.size + d));
      change({ size });
    };
    switch (e.key) {
      case 'Escape':
        if (!barsOn) setBarsOn(true);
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
        surface.current?.goChapter(cur, 'start');
        break;
      case 'End':
        e.preventDefault();
        surface.current?.goChapter(cur, 'end');
        break;
      case '/':
        e.preventDefault();
        openPanel('search');
        break;
      case 'b':
      case 'B':
        void toggleBookmark();
        break;
      case 'c':
      case 'C':
        openPanel('contents');
        break;
      case '+':
      case '=':
        sizeStep(1);
        break;
      case '-':
        sizeStep(-1);
        break;
      default:
        break;
    }
  };
  keyRef.current = onKey;

  useEffect(() => {
    if (!surfaceReady) return;
    const listener = (e: KeyboardEvent) => keyRef.current(e);
    window.addEventListener('keydown', listener);
    return () => window.removeEventListener('keydown', listener);
  }, [surfaceReady]);

  // The bars come back when the mouse reaches the top edge of a PC window.
  useEffect(() => {
    if (!surfaceReady || !window.matchMedia(FINE_POINTER).matches) return;
    const onMouse = (e: MouseEvent) => {
      if (e.clientY < 24) {
        barsTouched.current = true;
        setBarsOn(true);
      }
    };
    window.addEventListener('mousemove', onMouse);
    return () => window.removeEventListener('mousemove', onMouse);
  }, [surfaceReady]);

  // Layout and fonts.
  const spreadOn = wide && settings.mode === 'pages' && settings.spread === 'auto' && width >= SPREAD_MIN_WIDTH;
  const ownLoaded = settings.font.startsWith('own:') && fontOk.has(settings.font.slice(4));
  const family = fontFamily(settings.font, ownLoaded ? ownFamily(settings.font.slice(4)) : null);
  const theme = themeOf(settings.theme);
  const vars = {
    '--r-bg': theme.bg,
    '--r-text': theme.text,
    '--r-muted': theme.muted,
    '--r-link': theme.link,
    '--r-raised': theme.raised,
  } as unknown as CSSProperties;

  const chapters = book?.chapters ?? [];
  const offsets = useMemo(() => offsetsOf(chapters.map((c) => c.words)), [chapters]);
  const cur = here?.chapter ?? book?.spot?.chapter ?? 0;
  const fraction = last?.fraction ?? 0;
  const share = shareAt(offsets, cur, fraction);
  const atEnd = last?.place.atEnd ?? false;

  const endNote = (
    <footer className="flex flex-col gap-3 border-t pt-8" style={{ borderColor: 'var(--r-muted)' }}>
      <p className="text-lg font-semibold">The end</p>
      {justRead && <p className="text-sm" style={{ color: 'var(--r-muted)' }}>Marked as read</p>}
      {ongoing && <p className="text-sm" style={{ color: 'var(--r-muted)' }}>This fic is not finished yet</p>}
      <div className="flex flex-wrap gap-2">
        <Link to="/library" className="inline-flex min-h-11 items-center rounded-lg border px-4 text-sm" style={{ borderColor: 'var(--r-muted)', color: 'var(--r-text)' }}>
          Back to the library
        </Link>
      </div>
    </footer>
  );

  const outerStyle: CSSProperties = { ...vars, background: theme.bg, color: theme.text };

  if (state === 'loading') {
    return (
      <div className="reader-root fixed inset-0 flex items-center justify-center" style={outerStyle}>
        <TopStrip />
        <p aria-live="polite" style={{ color: theme.muted }}>
          Opening
        </p>
      </div>
    );
  }
  if (state === 'missing' || !book) {
    return (
      <div className="reader-root fixed inset-0 flex flex-col items-start gap-4 p-6" style={outerStyle}>
        <TopStrip />
        <p className="text-base">This fic is not in the library any more.</p>
        <button type="button" onClick={back} className="inline-flex min-h-11 items-center rounded-lg border px-4 text-sm" style={{ borderColor: theme.muted, color: theme.text }}>
          Back
        </button>
      </div>
    );
  }

  const pageText = last?.page ? `Page ${last.page.view + 1} of ${last.page.views} in this chapter` : null;
  const percent = percentOf(share, atEnd);
  // Pages know exactly how far the chapter is; a scrolled chapter goes by its length.
  const chapterShare = atEnd ? 1 : last?.page ? (last.page.view + 1) / Math.max(1, last.page.views) : fraction;
  const left = leftText(chapters[cur]?.words ?? 0, fraction);

  return (
    <div className="reader-root fixed inset-0 overflow-hidden" style={outerStyle}>
      <Surface
        ref={surface}
        bookId={id}
        chapters={chapters}
        settings={settings}
        wide={wide}
        spreadOn={spreadOn}
        safeTop={safeTop}
        fontFamily={family}
        start={book.spot}
        hit={hit}
        endNote={endNote}
        onMove={onMove}
        onTap={onTap}
        onNotice={onSurfaceNotice}
        onHold={(spot) => {
          // A held word opens the sheet only when no other panel is open over the text.
          if (panel === null) setFixAt({ chapter: spot.chapter, block: spot.block, char: spot.char });
        }}
      />

      {barsOn && (
        <TopBar
          safeTop={safeTop}
          title={book.title}
          chapter={chapters[cur]?.title ?? ''}
          bookmarked={!!bookmarkHere}
          onBack={back}
          onSearch={() => openPanel('search')}
          onBookmark={() => void toggleBookmark()}
          onContents={() => openPanel('contents')}
          onSettings={() => openPanel('settings')}
        />
      )}
      {!barsOn && settings.progress !== 'off' && (
        <ProgressLine
          share={settings.progress === 'fic' ? (atEnd ? 1 : share) : chapterShare}
          label={settings.progress === 'fic' ? 'Progress in this fic' : 'Progress in this chapter'}
        />
      )}
      {barsOn && !hitList && (
        <BottomBar
          chapterNo={cur + 1}
          chapterCount={chapters.length}
          percent={percent}
          left={left}
          pageText={pageText}
          share={share}
          total={offsets.total}
          onSlide={(words) => {
            const target = placeAtShare(offsets, offsets.total > 0 ? words / offsets.total : 0);
            surface.current?.goFraction(target.chapter, target.fraction);
          }}
          onPrev={() => surface.current?.goChapter(Math.max(0, cur - 1), 'start')}
          onNext={() => surface.current?.goChapter(Math.min(chapters.length - 1, cur + 1), 'start')}
        />
      )}
      {barsOn && hitList && (
        <HitBar
          index={hitList.index}
          count={hitList.hits.length}
          onPrev={() => hitList.index > 0 && goHit(hitList.hits, hitList.index - 1)}
          onNext={() => hitList.index < hitList.hits.length - 1 && goHit(hitList.hits, hitList.index + 1)}
          onClose={closeHits}
        />
      )}

      {panel === 'contents' && (
        <ContentsPanel
          tab={contentsTab}
          onTab={setContentsTab}
          chapters={chapters}
          current={cur}
          bookmarks={bookmarks}
          chapterTitleOf={(spot) => chapters[spot.chapter]?.title ?? ''}
          onGoChapter={(c) => {
            surface.current?.goChapter(c, 'start');
            setPanel(null);
          }}
          onGoSpot={(spot) => {
            surface.current?.goTo(spot);
            setPanel(null);
          }}
          onEditNote={(bid, note) => void editNote(bid, note)}
          onRemove={removeBookmark}
          undo={removedMark ? { id: removedMark.id } : null}
          onUndo={undoRemove}
          wide={wide}
          onClose={() => setPanel(null)}
        />
      )}
      {panel === 'search' && (
        <SearchPanel
          query={query}
          onQuery={onQuery}
          hits={searchHits}
          more={searchMore}
          busy={searchBusy}
          error={searchError}
          chapterTitle={(c) => chapters[c]?.title ?? ''}
          onPick={pickHit}
          wide={wide}
          onClose={() => setPanel(null)}
        />
      )}
      {panel === 'settings' && (
        <SettingsPanel
          settings={settings}
          onChange={change}
          fonts={fonts}
          fontProblems={fontProblems}
          badFonts={new Set(fonts.filter((f) => !fontOk.has(f.id)).map((f) => f.id))}
          onAddFont={() => {
            void api
              .pickFonts()
              .then(async (paths) => {
                if (!paths || paths.length === 0) return;
                const added = await api.fontsAdd(paths);
                setFonts(await api.fontsList());
                const problems = added.problems;
                setFontProblems(problems);
                for (const f of added.added) {
                  if (await loadOwnFont(f.id, api.assetUrl(f.path))) setFontOk((s) => new Set([...s, f.id]));
                }
                if (added.added.length > 0) change({ font: `own:${added.added[0].id}` });
              })
              .catch((e: unknown) => showNotice(errorText(e, 'The font could not be added.')));
          }}
          onRemoveFont={(fid) => {
            void api.fontsRemove(fid).then(async () => {
              setFonts(await api.fontsList());
              if (settingsRef.current.font === `own:${fid}`) change({ font: 'bitter' });
            });
          }}
          spreadAvailable={wide}
          wide={wide}
          onClose={() => setPanel(null)}
        />
      )}

      {fixAt && (
        <FixSheet
          ficId={id}
          spot={fixAt}
          wide={wide}
          onClose={() => setFixAt(null)}
          onChanged={() => surface.current?.reload()}
          onDone={(message) => {
            setFixAt(null);
            showNotice(message);
          }}
        />
      )}

      {notice && (
        <div role="status" className="reader-bar absolute bottom-24 left-1/2 z-40 flex max-w-[90%] -translate-x-1/2 items-center gap-3 rounded-lg border px-4 py-2 text-sm font-sans" style={{ background: theme.raised, color: theme.text, borderColor: theme.muted }}>
          <span>{notice.text}</span>
          {notice.undo && (
            <button
              type="button"
              onClick={() => {
                notice.undo?.();
                setNotice(null);
              }}
              className="inline-flex min-h-11 items-center px-2"
              style={{ color: theme.link }}
            >
              Undo
            </button>
          )}
        </div>
      )}
      {other && (
        <div role="region" aria-label="Another device" className="reader-bar absolute inset-x-0 bottom-0 z-40 flex flex-wrap items-center justify-between gap-3 border-t px-4 py-3 font-sans text-sm" style={{ background: theme.raised, color: theme.text, borderColor: theme.muted }}>
          <span className="min-w-0 max-w-full truncate">
            Chapter {other.spot.chapter + 1}, {other.pct}% on {other.name}
          </span>
          <div className="flex gap-2">
            <button
              type="button"
              className={btnPrimary}
              onClick={() => {
                knownStamp.current = other.at;
                surface.current?.goTo(other.spot);
                setOther(null);
              }}
            >
              Go there
            </button>
            <button
              type="button"
              className="inline-flex min-h-11 items-center rounded-lg border px-4"
              style={{ borderColor: theme.muted, color: theme.text }}
              onClick={() => {
                const spot = lastRef.current?.place;
                if (spot) {
                  void api.readerSaveSpot(id, spot.spot, spot.atEnd).then(() => {
                    knownStamp.current = Date.now();
                  });
                }
                setOther(null);
              }}
            >
              Stay here
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
