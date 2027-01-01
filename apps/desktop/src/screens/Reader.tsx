// The reader for one fic: puts the bars, the panels and the keys around the text. What each of them does is in
// lib/reader; the text is in components/reader/Surface.
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { useLocation, useNavigate, useParams } from 'react-router-dom';
import { api } from '../api';
import type { SearchHit, SpotPlace } from '../api/types';
import { BottomBar, HitBar, ProgressLine, TopBar, TopStrip } from '../components/reader/Chrome';
import { FixSheet } from '../components/reader/FixSheet';
import { EndNote, NoticeLine, OtherPlace } from '../components/reader/Overlays';
import { ContentsPanel, SearchPanel, SettingsPanel } from '../components/reader/Panels';
import { SelectionMenu } from '../components/reader/SelectionMenu';
import { Surface, type Hit, type Move, type SurfaceHandle } from '../components/reader/Surface';
import '../components/reader/reader.css';
import { ownFamily } from '../lib/reader/fonts';
import { leftText, offsetsOf, percentOf, placeAtShare, shareAt } from '../lib/reader/progress';
import { fontFamily, loadSettings, saveSettings, SIZE_MAX, SIZE_MIN, SPREAD_MIN_WIDTH, type ReaderSettings } from '../lib/reader/settings';
import { themeOf } from '../lib/reader/themes';
import { useBars } from '../lib/reader/useBars';
import { useBookmarks } from '../lib/reader/useBookmarks';
import { useBookSearch } from '../lib/reader/useBookSearch';
import { useNotice } from '../lib/reader/useNotice';
import { usePlace } from '../lib/reader/usePlace';
import { useReaderFonts } from '../lib/reader/useReaderFonts';
import { useReaderKeys } from '../lib/reader/useReaderKeys';
import { useSelectedText } from '../lib/reader/useSelectedText';
import { nextInSeries } from '../lib/series';
import { useWindowWidth } from '../lib/useWindowWidth';
import { useIsDesktop } from '../lib/useIsDesktop';
import { ListenBar } from '../components/ListenBar';
import { errorText } from '../lib/errors';
import { useListen } from '../state/ListenContext';
import { useLibrary } from '../state/LibraryContext';

const LISTEN_BAR = 53;

type Panel = 'contents' | 'search' | 'settings';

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
  const surface = useRef<SurfaceHandle>(null);

  const [panel, setPanel] = useState<Panel | null>(null);
  const panelRef = useRef<Panel | null>(null);
  panelRef.current = panel;
  const [contentsTab, setContentsTab] = useState<'chapters' | 'bookmarks'>('chapters');
  // The word held for the fix sheet ("Fix this line"), or null when it is shut.
  const [fixAt, setFixAt] = useState<SpotPlace | null>(null);

  const { notice, showNotice, clearNotice } = useNotice();
  const place = usePlace(id, surface, showNotice);
  const { state, book, last } = place;
  const ready = state === 'ready';
  const { barsOn, showBars, keepBars, barsJump, barsMoved, onTap } = useBars(ready);
  const marks = useBookmarks(id, book, last, showNotice);
  const search = useBookSearch(id);
  const { picked, setPicked, deletePicked, copyPicked } = useSelectedText(id, surface, showNotice);

  const placeMoved = place.onMove;
  const onMove = useCallback(
    (m: Move) => {
      placeMoved(m);
      barsMoved(m, panelRef.current !== null);
    },
    [placeMoved, barsMoved],
  );

  // Settings: applied at once, kept per device, and the place stays where it was.
  const [settings, setSettingsState] = useState<ReaderSettings>(() => loadSettings(wide));
  const settingsRef = useRef(settings);
  const change = useCallback((patch: Partial<ReaderSettings>) => {
    const next = { ...settingsRef.current, ...patch };
    settingsRef.current = next;
    setSettingsState(next);
    saveSettings(next);
  }, []);
  const onFont = useCallback((font: string) => change({ font }), [change]);
  const { fontOk, ...fonts } = useReaderFonts(() => settingsRef.current.font, onFont, showNotice);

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

  // The hit on the screen, among the others of its search.
  const [hitList, setHitList] = useState<{ hits: SearchHit[]; index: number } | null>(null);
  // What is read aloud, when it is this fic. The text goes along with it.
  const listen = useListen();
  const listening = listen.on && (listen.now.fic === id || listen.now.fic === undefined);
  const { fic: saidFic, chapter: saidChapter, block: saidBlock, char: saidChar = 0, len: saidLen = 0 } = listen.now;
  const said = useMemo<Hit | null>(
    () => (listen.on && saidFic === id && saidChapter !== undefined && saidBlock !== undefined ? { spot: { chapter: saidChapter, block: saidBlock, char: saidChar, text: '' }, len: Math.max(1, saidLen), said: true } : null),
    [listen.on, saidFic, id, saidChapter, saidBlock, saidChar, saidLen],
  );
  const startListening = () => {
    const at = last?.place.spot ?? book?.spot ?? { chapter: 0, block: 0, char: 0 };
    setHitList(null);
    void listen.start(id, { chapter: at.chapter, block: at.block, char: at.char }).catch((e: unknown) => showNotice(errorText(e, 'This fic could not be read aloud. Try again.')));
  };
  const listenProblem = listen.now.state === 'failed' ? (listen.now.problem ?? 'The voice stopped. Try again.') : null;
  useEffect(() => {
    if (listenProblem) showNotice(listenProblem);
  }, [listenProblem, showNotice]);
  const hit = useMemo<Hit | null>(() => {
    const h = hitList?.hits[hitList.index];
    return h ? { spot: { chapter: h.chapter, block: h.block, char: h.char, text: '' }, len: h.len } : null;
  }, [hitList]);
  const goHit = (hits: SearchHit[], index: number) => {
    const h = hits[index];
    if (!h) return;
    barsJump();
    setHitList({ hits, index });
    surface.current?.goTo({ chapter: h.chapter, block: h.block, char: h.char, text: '' }, true);
  };

  const goHitRef = useRef(goHit);
  goHitRef.current = goHit;

  // Opened at something the search through every fic found. The place in the fic is one press away.
  const find = (location.state as { find?: { query: string; index: number } } | null)?.find;
  const findRef = useRef(find);
  useEffect(() => {
    const f = findRef.current;
    if (!ready || !f) return;
    findRef.current = undefined;
    const before = book?.spot ?? null;
    void api
      .readerSearch(id, f.query)
      .then(({ hits }) => {
        goHitRef.current(hits, Math.min(f.index, hits.length - 1));
        if (before) showNotice('Went to the words', () => surface.current?.goTo(before), 8000);
      })
      .catch(() => {});
    // Once, when the fic is ready.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ready]);

  const openPanel = (p: Panel) => {
    // A panel the person opened is their choice: the first-open timer must not hide the bars under it.
    keepBars();
    if (p === 'contents') setContentsTab('chapters');
    setPanel(p);
  };
  const closePanel = () => setPanel(null);

  const back = () => {
    if (location.key !== 'default') navigate(-1);
    else navigate('/library');
  };

  const { fics } = useLibrary();
  const next = useMemo(() => nextInSeries(fics ?? [], id), [fics, id]);
  const chapters = book?.chapters ?? [];
  const offsets = useMemo(() => offsetsOf(chapters.map((c) => c.words)), [chapters]);
  const cur = last?.place.spot?.chapter ?? book?.spot?.chapter ?? 0;
  const fraction = last?.fraction ?? 0;
  const share = shareAt(offsets, cur, fraction);
  const atEnd = last?.place.atEnd ?? false;

  useReaderKeys(ready, {
    surface,
    chapter: cur,
    panelOpen: panel !== null,
    showBars,
    openPanel,
    toggleBookmark: () => void marks.toggleBookmark(),
    resize: (step) => change({ size: Math.min(SIZE_MAX, Math.max(SIZE_MIN, settingsRef.current.size + step)) }),
  });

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

  // Older web views take the colours of marked text (::highlight) from the root of the page only.
  useEffect(() => {
    const root = document.documentElement.style;
    root.setProperty('--r-link', theme.link);
    root.setProperty('--r-bg', theme.bg);
    root.setProperty('--r-muted', theme.muted);
  }, [theme]);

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
        bottom={listening ? LISTEN_BAR : 0}
        fontFamily={family}
        start={book.spot}
        hit={hit ?? said}
        endNote={<EndNote justRead={place.justRead} ongoing={place.ongoing} next={next} />}
        onMove={onMove}
        onTap={onTap}
        onNotice={showNotice}
        onHold={(spot) => {
          // A held word opens the sheet only when no other panel is open over the text.
          if (panel === null) setFixAt({ chapter: spot.chapter, block: spot.block, char: spot.char });
        }}
        onSelected={(sel) => {
          if (panel === null) setPicked(sel);
        }}
      />
      {picked && (
        <SelectionMenu picked={picked} onDelete={() => void deletePicked(picked)} onCopy={() => copyPicked(picked)} onClose={() => setPicked(null)} />
      )}

      {barsOn && (
        <TopBar
          safeTop={safeTop}
          title={book.title}
          chapter={chapters[cur]?.title ?? ''}
          bookmarked={!!marks.bookmarkHere}
          onBack={back}
          onSearch={() => openPanel('search')}
          onBookmark={() => void marks.toggleBookmark()}
          onContents={() => openPanel('contents')}
          onSettings={() => openPanel('settings')}
        />
      )}
      {!barsOn && !listening && settings.progress !== 'off' && (
        <ProgressLine
          share={settings.progress === 'fic' ? (atEnd ? 1 : share) : chapterShare}
          label={settings.progress === 'fic' ? 'Progress in this fic' : 'Progress in this chapter'}
        />
      )}
      {barsOn && !hitList && !listening && (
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
          onListen={listen.can ? startListening : null}
        />
      )}
      {listening && !hitList && (
        <div className="reader-bar absolute inset-x-0 bottom-0 z-20 flex flex-col justify-center border-t px-3" style={{ height: LISTEN_BAR, background: 'var(--r-bg)', color: 'var(--r-text)', borderColor: 'var(--r-muted)' }}>
          <ListenBar inReader />
        </div>
      )}
      {barsOn && hitList && (
        <HitBar
          index={hitList.index}
          count={hitList.hits.length}
          onPrev={() => hitList.index > 0 && goHit(hitList.hits, hitList.index - 1)}
          onNext={() => hitList.index < hitList.hits.length - 1 && goHit(hitList.hits, hitList.index + 1)}
          onClose={() => setHitList(null)}
        />
      )}

      {panel === 'contents' && (
        <ContentsPanel
          tab={contentsTab}
          onTab={setContentsTab}
          chapters={chapters}
          current={cur}
          bookmarks={marks.bookmarks}
          chapterTitleOf={(spot) => chapters[spot.chapter]?.title ?? ''}
          onGoChapter={(c) => {
            surface.current?.goChapter(c, 'start');
            closePanel();
          }}
          onGoSpot={(spot) => {
            surface.current?.goTo(spot);
            closePanel();
          }}
          onEditNote={(bid, note) => void marks.editNote(bid, note)}
          onRemove={marks.removeBookmark}
          undo={marks.removedMark ? { id: marks.removedMark.id } : null}
          onUndo={marks.undoRemove}
          wide={wide}
          onClose={closePanel}
        />
      )}
      {panel === 'search' && (
        <SearchPanel
          {...search}
          chapterTitle={(c) => chapters[c]?.title ?? ''}
          onPick={(index) => {
            goHit(search.hits, index);
            closePanel();
          }}
          wide={wide}
          onClose={closePanel}
        />
      )}
      {panel === 'settings' && (
        <SettingsPanel
          settings={settings}
          onChange={change}
          {...fonts}
          spreadAvailable={wide}
          wide={wide}
          onClose={closePanel}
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

      {notice && <NoticeLine notice={notice} onClose={clearNotice} />}
      {place.other && (
        <OtherPlace text={`Chapter ${place.other.spot.chapter + 1}, ${place.other.pct}% on ${place.other.name}`} onGo={place.goThere} onStay={place.stayHere} />
      )}
    </div>
  );
}
