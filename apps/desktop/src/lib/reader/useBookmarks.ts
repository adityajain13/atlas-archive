import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../../api';
import type { Bookmark, ReaderBook } from '../../api/types';
import type { Move } from '../../components/reader/Surface';
import { errorText } from '../errors';
import { compareSpots, spotOnScreen } from './progress';
import type { ShowNotice } from './useNotice';

const UNDO_MS = 5000;

function sortBookmarks(list: Bookmark[]): Bookmark[] {
  return [...list].sort((a, b) => compareSpots(a.spot, b.spot) || a.created_at.localeCompare(b.created_at));
}

// The bookmarks of the open fic, and the one on the screen now.
export function useBookmarks(id: number, book: ReaderBook | null, last: Move | null, showNotice: ShowNotice) {
  const [bookmarks, setBookmarks] = useState<Bookmark[]>([]);
  const [removedMark, setRemovedMark] = useState<Bookmark | null>(null);
  const removeTimer = useRef<{ mark: Bookmark; timer: ReturnType<typeof setTimeout> } | null>(null);
  useEffect(() => {
    if (book) setBookmarks(sortBookmarks(book.bookmarks));
  }, [book]);

  // A removed one can be put back for a few seconds before it goes.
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
    const timer = setTimeout(() => finishRemove(), UNDO_MS);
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

  return { bookmarks, bookmarkHere, removedMark, toggleBookmark, removeBookmark, undoRemove, editNote };
}
