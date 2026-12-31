import { useEffect, useState } from 'react';
import { api } from '../../api';
import type { FicDetail } from '../../api/types';

// Where the reader last was in a fic, in words a button can show. Only asked for a fic that has been opened.
export function useResume(id: number, detail: FicDetail | null): string | null {
  const [resume, setResume] = useState<string | null>(null);
  const progress = detail?.progress ?? null;
  const chapterTotal = detail?.chapters ?? 0;
  const removedNow = detail?.removed ?? false;
  useEffect(() => {
    if (progress === null || removedNow) {
      setResume(null);
      return;
    }
    let live = true;
    api
      .readerOpen(id)
      .then((book) => {
        if (live && book.spot) setResume(`Chapter ${book.spot.chapter + 1} of ${chapterTotal}, ${Math.round(progress * 100)}%`);
      })
      .catch(() => {
        if (live) setResume(null);
      });
    return () => {
      live = false;
    };
  }, [id, progress, chapterTotal, removedNow]);
  return resume;
}
