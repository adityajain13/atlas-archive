import { useEffect, useMemo, useRef, useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { api } from '../api';
import type { FoundIn } from '../api/types';
import { Notice } from '../components/Notice';
import { fieldCls } from '../components/ui';
import { errorText } from '../lib/errors';
import { formatNumber, plural } from '../lib/format';
import { useRestoreScroll } from '../lib/useRestoreScroll';
import { useSubscription } from '../lib/useSubscription';
import { useLibrary } from '../state/LibraryContext';

const WAIT_MS = 400;
// One letter is in every fic.
const SHORTEST = 2;
let runs = 0;

interface Search {
  query: string;
  found: FoundIn[];
  done: number;
  busy: boolean;
}
const NOTHING: Search = { query: '', found: [], done: 0, busy: false };
// The last search, so that coming back from a fic shows it as it was.
let kept = NOTHING;

// A search through the text of every fic. What it finds is shown as it comes.
export function SearchAll() {
  const { fics } = useLibrary();
  const [params, setParams] = useSearchParams();
  const q = params.get('q') ?? '';
  const [search, setSearch] = useState<Search>(() => (kept.query === q.trim() && !kept.busy ? kept : NOTHING));
  const [error, setError] = useState<string | null>(null);
  const run = useRef(0);
  useRestoreScroll(fics !== null);
  useEffect(() => {
    kept = search;
  }, [search]);

  useSubscription(api.onSearchFound, (f) => {
    if (f.run !== run.current) return;
    setSearch((s) => ({ ...s, done: Math.max(s.done, f.done), found: f.found ? [...s.found, f.found] : s.found }));
  });

  const query = q.trim();
  useEffect(() => {
    if (kept.query === query && !kept.busy) return;
    const n = (runs += 1);
    run.current = n;
    setError(null);
    const looks = query.length >= SHORTEST;
    setSearch({ ...NOTHING, query, busy: looks });
    const timer = setTimeout(
      () => {
        api.searchAll(looks ? query : '', n).then(
          () => run.current === n && setSearch((s) => ({ ...s, busy: false })),
          (e: unknown) => {
            if (run.current !== n) return;
            setError(errorText(e, 'The search did not work. Try again.'));
            setSearch((s) => ({ ...s, busy: false }));
          },
        );
      },
      looks ? WAIT_MS : 0,
    );
    return () => clearTimeout(timer);
  }, [query]);
  // Leaving the page ends a search that still runs.
  useEffect(
    () => () => {
      if (kept.busy) {
        kept = NOTHING;
        run.current = -1;
        void api.searchAll('', (runs += 1)).catch(() => {});
      }
    },
    [],
  );

  // The fics with the most of it come first, once it is known how many that is.
  const list = useMemo(() => {
    const byId = new Map((fics ?? []).map((f) => [f.id, f]));
    const rows = search.found.flatMap((x) => {
      const fic = byId.get(x.fic_id);
      return fic ? [{ ...x, fic }] : [];
    });
    return search.busy ? rows : rows.sort((a, b) => b.count - a.count || a.fic.title.localeCompare(b.fic.title));
  }, [search, fics]);
  const total = (fics ?? []).filter((f) => !f.removed).length;
  const places = list.reduce((n, x) => n + x.count, 0);

  return (
    <div className="flex flex-col gap-6 lg:max-w-4xl">
      <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Search every fic</h1>
      <input
        type="search"
        aria-label="Words to find"
        autoFocus
        value={q}
        onChange={(e) => setParams(e.target.value ? { q: e.target.value } : {}, { replace: true })}
        placeholder="A line you remember, a name, a place"
        className={fieldCls}
      />
      {error && <Notice>{error}</Notice>}
      {query.length >= SHORTEST && (
        <div className="flex flex-col gap-2">
          <p aria-live="polite" className="text-sm text-muted lg:text-base">
            {search.busy
              ? `Searching, ${formatNumber(Math.min(search.done, total))} of ${plural(total, 'fic', 'fics')}`
              : list.length === 0
                ? `Nothing in ${plural(total, 'fic', 'fics')}. The words must be next to each other, as in the text.`
                : `${plural(places, 'place', 'places')} in ${plural(list.length, 'fic', 'fics')}`}
          </p>
          {search.busy && (
            <div className="h-1 w-full overflow-hidden rounded-full bg-field" aria-hidden="true">
              <div className="h-full bg-moss transition-[width]" style={{ width: `${total === 0 ? 0 : Math.min(100, (search.done / total) * 100)}%` }} />
            </div>
          )}
        </div>
      )}
      {list.length > 0 && (
        <ul className="flex flex-col gap-4">
          {list.map(({ fic, count, hits, titles }) => (
            <li key={fic.id} className="overflow-hidden rounded-2xl border border-line bg-surface">
              <div className="flex items-baseline justify-between gap-4 border-b border-line px-4 py-3">
                <Link to={`/fic/${fic.id}`} className="min-w-0 truncate text-base font-medium hover:underline lg:text-lg">
                  {fic.title}
                  <span className="font-normal text-muted"> · {fic.author}</span>
                </Link>
                <span className="shrink-0 text-sm text-muted lg:text-base">{plural(count, 'place', 'places')}</span>
              </div>
              <ul className="divide-y divide-line">
                {hits.map((h, i) => (
                  <li key={`${h.chapter}-${h.block}-${h.char}`}>
                    <Link to={`/read/${fic.id}`} state={{ find: { query: search.query, index: i } }} className="block px-4 py-3 hover:bg-lineSoft">
                      <span className="block truncate text-sm text-muted">{titles[i]}</span>
                      <span className="mt-1 block text-base">
                        {h.before}
                        <mark className="rounded bg-mossDeep px-0.5 text-mossLight">{h.hit}</mark>
                        {h.after}
                      </span>
                    </Link>
                  </li>
                ))}
              </ul>
              {count > hits.length && (
                <Link to={`/read/${fic.id}`} state={{ find: { query: search.query, index: hits.length } }} className="block border-t border-line px-4 py-3 text-sm text-mossLight hover:underline lg:text-base">
                  {plural(count - hits.length, 'more place', 'more places')} in this fic
                </Link>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
