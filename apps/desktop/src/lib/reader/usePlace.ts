import { useCallback, useEffect, useRef, useState, type RefObject } from 'react';
import { api } from '../../api';
import type { FicDetail, ReaderBook, ReadingStatus, Spot } from '../../api/types';
import type { Move, SurfaceHandle } from '../../components/reader/Surface';
import { useSync } from '../../state/SyncContext';
import { useSubscription } from '../useSubscription';
import { offsetsOf, percentOf, shareAt } from './progress';
import { createSaver, type Place, type Saver } from './saver';
import type { ShowNotice } from './useNotice';

const SYNC_EVERY_MS = 120_000;
const OTHER_UNDO_MS = 6000;
// A story that is all on the first screen counts as read after this long with it.
const SHORT_STORY_MS = 5000;

function sameSpot(a: Spot, b: Spot): boolean {
  return a.chapter === b.chapter && a.block === b.block && a.char === b.char;
}

// Opens a fic and keeps the place in it: saved while it is read, and compared with where another device was.
export function usePlace(id: number, surface: RefObject<SurfaceHandle>, showNotice: ShowNotice) {
  const sync = useSync();
  const syncSoonRef = useRef(sync.syncSoon);
  syncSoonRef.current = sync.syncSoon;
  const [state, setState] = useState<'loading' | 'ready' | 'missing'>('loading');
  const ready = state === 'ready';
  const [book, setBook] = useState<ReaderBook | null>(null);
  const [ongoing, setOngoing] = useState(false);
  const [justRead, setJustRead] = useState(false);
  const [last, setLast] = useState<Move | null>(null);
  const lastRef = useRef<Move | null>(null);
  const [other, setOther] = useState<{ name: string; spot: Spot; pct: number; at: number } | null>(null);
  const statusRef = useRef<ReadingStatus | null>(null);
  const knownStamp = useRef(0);
  const movedRef = useRef(false);
  const firstOpen = useRef(false);
  const shortTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => () => {
    if (shortTimer.current) clearTimeout(shortTimer.current);
  }, []);
  const saverRef = useRef<Saver | null>(null);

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

  // Opening the fic. A fic opened for the first time becomes Reading on the library's side.
  useEffect(() => {
    let live = true;
    Promise.all([api.readerOpen(id), api.getFic(id).catch((): FicDetail | null => null)])
      .then(([b, detail]) => {
        if (!live) return;
        setBook(b);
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

  // Saves the place when the page is left or hidden, and asks the sync to run soon on the phone.
  useEffect(() => {
    if (!ready) return;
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
  }, [ready, ensureSaver]);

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
  }, [id, surface, showNotice]);

  useSubscription(api.onLibraryChanged, () => void checkOther(), ready);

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
          }, SHORT_STORY_MS);
        }
      }
      if (m.restore && m.user) {
        // A jump the person asked for is new: the place is saved, not taken as the one on screen.
        saver.restored(null);
        saver.moved(m.place);
      } else if (m.user && !m.restore) saver.moved(m.place);
    },
    [ensureSaver],
  );

  const goThere = () => {
    if (!other) return;
    knownStamp.current = other.at;
    surface.current?.goTo(other.spot);
    setOther(null);
  };
  const stayHere = () => {
    const place = lastRef.current?.place;
    if (place) {
      void api.readerSaveSpot(id, place.spot, place.atEnd).then(() => {
        knownStamp.current = Date.now();
      });
    }
    setOther(null);
  };

  return { state, book, ongoing, justRead, last, onMove, other, goThere, stayHere };
}
