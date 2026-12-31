import { useRef, useState } from 'react';
import { api } from '../../api';
import type { SearchHit } from '../../api/types';
import { errorText } from '../errors';

const WAIT_MS = 250;

// The search in the open fic. What was found stays while its panel is shut.
export function useBookSearch(id: number) {
  const [query, setQuery] = useState('');
  const [searchHits, setSearchHits] = useState<SearchHit[]>([]);
  const [searchMore, setSearchMore] = useState(false);
  const [searchBusy, setSearchBusy] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const searchSeq = useRef(0);
  const searchTimer = useRef<ReturnType<typeof setTimeout>>();

  // It starts when the typing stops, and an answer to an old query is dropped.
  const onQuery = (q: string) => {
    setQuery(q);
    clearTimeout(searchTimer.current);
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
    }, WAIT_MS);
  };

  return { query, onQuery, hits: searchHits, more: searchMore, busy: searchBusy, error: searchError };
}
