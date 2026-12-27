import { useDeferredValue, useEffect, useMemo, useRef, useState, type ChangeEvent } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { api } from '../api';
import type { FicSummary, ReadingStatus } from '../api/types';
import { Check } from '../components/Check';
import { Loading } from '../components/Loading';
import { Notice } from '../components/Notice';
import { btnPrimary, btnSecondary, chipCls, selectCls } from '../components/ui';
import { errorText } from '../lib/errors';
import { registerBack } from '../lib/backStack';
import { FIC_STATUS_LABEL, READING_LABEL, SITE_LABEL } from '../lib/labels';
import { formatNumber, plural } from '../lib/format';
import { firstDirection, type SortDir, type SortKey } from '../lib/sortFics';
import { applyFilters, hasActiveFilter, LENGTHS, parseFilters, READING, serializeFilters, SITES, STORY, type Filters } from '../lib/filters';
import { useRestoreScroll } from '../lib/useRestoreScroll';
import { useIsDesktop } from '../lib/useIsDesktop';
import { useWindowRange } from '../lib/useWindowRange';
import { useLibrary } from '../state/LibraryContext';
import { useImport } from '../state/ImportContext';

const COLUMNS: { key: SortKey; label: string }[] = [
  { key: 'title', label: 'Title' },
  { key: 'author', label: 'Author' },
  { key: 'fandom', label: 'Fandom' },
  { key: 'pairing', label: 'Pairing' },
  { key: 'words', label: 'Words' },
  { key: 'reading', label: 'Reading' },
];

const SORT_LABEL: Record<SortKey, string> = {
  title: 'Title',
  author: 'Author',
  fandom: 'Fandom',
  pairing: 'Pairing',
  words: 'Words',
  status: 'Status',
  reading: 'Reading',
};

const TABLE_ROW = 52;
const LIST_ITEM = 76;

function fandomText(fic: FicSummary): string {
  return fic.fandoms.map((f) => f.name).join(' / ') || 'No fandom';
}

function FicTitle({ fic }: { fic: FicSummary }) {
  return (
    <span className="flex min-w-0 max-w-full items-center gap-2">
      {/* On a phone the link's tap area is 44px tall. The extra padding is cancelled by the margin, so the row does not change. */}
      <Link to={`/fic/${fic.id}`} title={fic.title} className="min-w-0 truncate font-medium text-text hover:underline max-lg:-my-2.5 max-lg:py-2.5">
        {fic.title}
      </Link>
      {fic.removed && <span className="rounded-full border border-edgeWarn px-2 text-xs text-mutedWarn">Removed</span>}
      {/* The story's own state is shown only when it is ongoing or abandoned; Finished and Unknown need no tag. */}
      {(fic.fic_status === 'ongoing' || fic.fic_status === 'abandoned') && (
        <span className="shrink-0 text-xs text-muted">{FIC_STATUS_LABEL[fic.fic_status]}</span>
      )}
    </span>
  );
}

export function AllFics() {
  const { fics, error, reload } = useLibrary();
  const { openSheet } = useImport();
  const [params, setParams] = useSearchParams();
  const filters = useMemo(() => parseFilters(params), [params]);
  const deferredQ = useDeferredValue(filters.q);
  const [selected, setSelected] = useState<Set<number>>(() => new Set());
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [filtersOpen, setFiltersOpen] = useState(false);
  const desktop = useIsDesktop();
  // On a phone the filters are a panel that the back button closes. On a desktop they are always shown.
  useEffect(() => {
    if (!filtersOpen || desktop) return;
    return registerBack(() => setFiltersOpen(false));
  }, [filtersOpen, desktop]);
  const resultsRef = useRef<HTMLDivElement>(null);
  useRestoreScroll(fics !== null);

  const update = (patch: Partial<Filters>) => setParams(serializeFilters({ ...filters, ...patch }), { replace: true });

  const options = useMemo(() => {
    const list = fics ?? [];
    const fandomMap = new Map<number, string>();
    const pairings = new Set<string>();
    for (const f of list) {
      for (const x of f.fandoms) fandomMap.set(x.id, x.name);
      if (f.pairing) pairings.add(f.pairing);
    }
    return {
      fandoms: [...fandomMap.entries()].sort((a, b) => a[1].localeCompare(b[1], 'en', { sensitivity: 'base' })),
      pairings: [...pairings].sort((a, b) => a.localeCompare(b, 'en', { sensitivity: 'base' })),
    };
  }, [fics]);

  const rows = useMemo(() => {
    if (!fics) return [];
    return applyFilters(fics, { ...filters, q: deferredQ });
  }, [fics, filters, deferredQ]);

  // Only the rows near the screen are drawn; the rest of the height is spacers.
  const [first, last] = useWindowRange(rows.length, desktop ? TABLE_ROW : LIST_ITEM, resultsRef);
  const shown = rows.slice(first, last);
  const activeFilters =
    [filters.fandom, filters.pairing, filters.reading, filters.length, filters.story, filters.site].filter(Boolean).length +
    (filters.removed ? 1 : 0);

  const sortBy = (key: SortKey) => {
    if (filters.sort === key) update({ sort: key, dir: filters.dir === 'asc' ? 'desc' : 'asc' });
    else update({ sort: key, dir: firstDirection(key) });
  };

  const ariaSort = (key: SortKey): 'ascending' | 'descending' | 'none' => {
    if (filters.sort !== key) return 'none';
    return filters.dir === 'asc' ? 'ascending' : 'descending';
  };

  const toggle = (id: number) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const allShownSelected = rows.length > 0 && rows.every((r) => selected.has(r.id));
  const toggleAll = () =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (allShownSelected) rows.forEach((r) => next.delete(r.id));
      else rows.forEach((r) => next.add(r.id));
      return next;
    });

  const setStatus = async (status: ReadingStatus) => {
    const ids = [...selected];
    if (ids.length === 0) return;
    setBusy(true);
    setActionError(null);
    try {
      await api.setReadingStatus(ids, status);
      setSelected(new Set());
      setNotice(`${plural(ids.length, 'fic', 'fics')} marked ${READING_LABEL[status].toLowerCase()}.`);
      await reload();
    } catch (e) {
      setActionError(errorText(e, 'The reading status could not be changed. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  const clear = () => setParams(new URLSearchParams(), { replace: true });
  const active = hasActiveFilter(filters);

  if (error && !fics) {
    return (
      <div className="flex flex-col gap-4 pt-6">
        <Notice>{error}</Notice>
        <div>
          <button type="button" onClick={() => void reload()} className={btnSecondary}>
            Try again
          </button>
        </div>
      </div>
    );
  }
  if (!fics) return <Loading label="Loading the fics" />;

  const hasAny = fics.some((f) => !f.removed) || filters.removed;
  const sortSelect = (
    <select
      aria-label="Sort by"
      value={filters.sort}
      onChange={(e: ChangeEvent<HTMLSelectElement>) => update({ sort: e.target.value as SortKey, dir: firstDirection(e.target.value as SortKey) })}
      className={selectCls}
    >
      {COLUMNS.map((c) => (
        <option key={c.key} value={c.key}>
          Sort: {SORT_LABEL[c.key]}
        </option>
      ))}
    </select>
  );

  return (
    <div>
      <header className="flex flex-wrap items-end justify-between gap-4">
        <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">All fics</h1>
        <div className="w-full sm:w-72 lg:w-80">
          <label className="sr-only" htmlFor="fic-search">
            Search fics
          </label>
          <input
            id="fic-search"
            type="search"
            value={filters.q}
            onChange={(e) => update({ q: e.target.value })}
            placeholder="Search title, author, fandom, pairing"
            className="h-11 w-full rounded-lg border border-fieldEdge bg-field px-3 text-base text-text placeholder:text-faint focus:border-moss focus:outline-none"
          />
        </div>
      </header>

      <div className="mt-6 lg:hidden">
        <button
          type="button"
          aria-expanded={filtersOpen}
          aria-controls="fic-filters"
          onClick={() => setFiltersOpen((v) => !v)}
          className={`${chipCls} lg:hidden`}
        >
          Filters{activeFilters ? `, ${activeFilters} on` : ''}
        </button>
      </div>
      <div id="fic-filters" role="group" aria-label="Filters" className={`${filtersOpen ? 'flex' : 'hidden'} mt-3 flex-wrap items-center gap-2 lg:mt-6 lg:flex`}>
        <select aria-label="Fandom" value={filters.fandom} onChange={(e) => update({ fandom: e.target.value })} className={`${selectCls} !max-w-[11rem]`}>
          <option value="">All fandoms</option>
          {options.fandoms.map(([id, name]) => (
            <option key={id} value={String(id)}>
              {name}
            </option>
          ))}
        </select>
        <select aria-label="Pairing" value={filters.pairing} onChange={(e) => update({ pairing: e.target.value })} className={`${selectCls} !max-w-[11rem]`}>
          <option value="">All pairings</option>
          <option value="none">No pairing</option>
          {options.pairings.map((p) => (
            <option key={p} value={p}>
              {p}
            </option>
          ))}
        </select>
        <select aria-label="Reading status" value={filters.reading} onChange={(e) => update({ reading: e.target.value as Filters['reading'] })} className={selectCls}>
          <option value="">Any reading status</option>
          {READING.map((r) => (
            <option key={r.value} value={r.value}>
              {r.label}
            </option>
          ))}
        </select>
        <select aria-label="Length" value={filters.length} onChange={(e) => update({ length: e.target.value as Filters['length'] })} className={selectCls}>
          <option value="">Any length</option>
          {LENGTHS.map((l) => (
            <option key={l.value} value={l.value}>
              {l.label}
            </option>
          ))}
        </select>
        <select aria-label="Story" value={filters.story} onChange={(e) => update({ story: e.target.value as Filters['story'] })} className={selectCls}>
          <option value="">Any story</option>
          {STORY.map((s) => (
            <option key={s.value} value={s.value}>
              {s.label}
            </option>
          ))}
        </select>
        <button
          type="button"
          aria-pressed={filters.news}
          onClick={() => update({ news: !filters.news })}
          className={`${selectCls} px-3 ${filters.news ? 'border-moss text-mossLight' : ''}`}
        >
          New chapters
        </button>
        <select aria-label="Site" value={filters.site} onChange={(e) => update({ site: e.target.value as Filters['site'] })} className={selectCls}>
          <option value="">Any site</option>
          {SITES.map((s) => (
            <option key={s.value} value={s.value}>
              {s.label}
            </option>
          ))}
        </select>
        <button type="button" aria-pressed={filters.removed} onClick={() => update({ removed: !filters.removed })} className={chipCls}>
          Removed
        </button>
        {active && (
          <button type="button" onClick={clear} className="inline-flex min-h-11 items-center rounded-lg px-3 text-sm text-mossLight hover:underline lg:text-base">
            Clear filters
          </button>
        )}
      </div>

      <div className="mt-4 flex flex-wrap items-center gap-3 text-sm text-muted lg:text-base">
        <p aria-live="polite">{plural(rows.length, 'fic', 'fics')}</p>
        <span className="lg:hidden">{sortSelect}</span>
        <button
          type="button"
          onClick={() => update({ dir: (filters.dir === 'asc' ? 'desc' : 'asc') as SortDir })}
          className="inline-flex min-h-11 items-center rounded-lg px-3 text-sm text-mossLight hover:underline lg:hidden"
        >
          {filters.dir === 'asc' ? 'Ascending' : 'Descending'}
        </button>
      </div>

      {notice && !selected.size && (
        <p role="status" className="mt-4 text-sm text-mossLight lg:text-base">
          {notice}
        </p>
      )}
      {actionError && <Notice className="mt-4">{actionError}</Notice>}

      {selected.size > 0 && (
        <div role="region" aria-label="Selected fics" className="mt-4 flex flex-wrap items-center gap-2 rounded-2xl border border-line bg-surface p-3">
          <p className="px-2 text-sm lg:text-base">{formatNumber(selected.size)} selected</p>
          {READING.map((r) => (
            <button key={r.value} type="button" disabled={busy} onClick={() => void setStatus(r.value)} className={btnSecondary}>
              Mark {r.label.toLowerCase()}
            </button>
          ))}
          <button type="button" onClick={() => setSelected(new Set())} className="inline-flex min-h-11 items-center rounded-lg px-3 text-sm text-mossLight hover:underline lg:text-base">
            Clear selection
          </button>
        </div>
      )}

      <div ref={resultsRef}>
      {rows.length === 0 ? (
        <div className="mt-8 rounded-2xl border border-line bg-surface p-6 text-center">
          {hasAny ? (
            <>
              <p className="text-base">Nothing matches these filters.</p>
              {active && (
                <button type="button" onClick={clear} className={`${btnSecondary} mt-4`}>
                  Clear filters
                </button>
              )}
            </>
          ) : (
            <>
              <p className="text-base">No fics yet.</p>
              <button type="button" onClick={openSheet} className={`${btnPrimary} mt-4`}>
                Add fics
              </button>
            </>
          )}
        </div>
      ) : desktop ? (
        // Wide screens: a real table. The checkbox and title columns stay put while the rest scrolls inside the card.
        // Rows outside the window are spacers, so aria-rowcount still says how many there are.
        <div className="mt-4 overflow-x-auto rounded-2xl border border-line bg-surface">
          <table aria-rowcount={rows.length + 1} className="w-full min-w-[860px] table-fixed border-collapse text-left text-base">
            <caption className="sr-only">Fics, {rows.length} shown</caption>
            <colgroup>
              <col className="w-14" />
              <col />
              <col className="w-[13%]" />
              <col className="w-[14%]" />
              <col className="w-[14%]" />
              <col className="w-[100px]" />
              <col className="w-[100px]" />
              <col className="w-[100px]" />
            </colgroup>
            <thead>
              <tr className="border-b border-line text-sm text-muted">
                <th scope="col" className="sticky left-0 z-10 bg-surface px-1 py-3">
                  <Check label="Select all shown fics" checked={allShownSelected} onChange={toggleAll} />
                </th>
                {COLUMNS.map((c, i) => (
                  <th
                    key={c.key}
                    scope="col"
                    aria-sort={ariaSort(c.key)}
                    className={`${i === 0 ? 'sticky left-14 z-10 bg-surface' : ''} px-4 py-3 font-normal`}
                  >
                    <button type="button" onClick={() => sortBy(c.key)} className="inline-flex min-h-11 items-center gap-1 hover:text-text">
                      {c.label}
                      <span aria-hidden="true">{filters.sort === c.key ? (filters.dir === 'asc' ? '▲' : '▼') : ''}</span>
                    </button>
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {first > 0 && (
                <tr aria-hidden="true" style={{ height: first * TABLE_ROW }}>
                  <td colSpan={COLUMNS.length + 1} />
                </tr>
              )}
              {shown.map((fic, i) => (
                <tr key={fic.id} aria-rowindex={first + i + 2} className="h-[52px] border-b border-line last:border-b-0 hover:bg-line/40">
                  <td className="sticky left-0 z-10 bg-surface px-1">
                    <Check label={`Select ${fic.title}`} checked={selected.has(fic.id)} onChange={() => toggle(fic.id)} />
                  </td>
                  <td className="sticky left-14 z-10 bg-surface px-4">
                    <FicTitle fic={fic} />
                  </td>
                  <td title={fic.author} className="truncate px-4 text-muted">{fic.author}</td>
                  <td title={fandomText(fic)} className="truncate px-4 text-muted">{fandomText(fic)}</td>
                  <td title={fic.pairing ?? undefined} className="truncate px-4 text-muted">{fic.pairing ?? 'No pairing'}</td>
                  <td className="px-4 tabular-nums">{formatNumber(fic.words)}</td>
                  <td className="px-4">{READING_LABEL[fic.reading_status]}</td>
                </tr>
              ))}
              {last < rows.length && (
                <tr aria-hidden="true" style={{ height: (rows.length - last) * TABLE_ROW }}>
                  <td colSpan={COLUMNS.length + 1} />
                </tr>
              )}
            </tbody>
          </table>
        </div>
      ) : (
        // Phones and small windows: each fic is a fixed-height, two-line item. The list pads itself for the rows not drawn.
        <ul
          aria-label="Fics"
          style={{ paddingTop: first * LIST_ITEM, paddingBottom: (rows.length - last) * LIST_ITEM }}
          className="mt-4 divide-y divide-line overflow-hidden rounded-2xl border border-line bg-surface"
        >
          {shown.map((fic) => (
            <li key={fic.id} style={{ height: LIST_ITEM }} className="flex items-center gap-2 px-2">
              <Check label={`Select ${fic.title}`} checked={selected.has(fic.id)} onChange={() => toggle(fic.id)} />
              <div className="min-w-0 flex-1 pr-2">
                <div className="flex items-baseline justify-between gap-3">
                  <FicTitle fic={fic} />
                  <span className="shrink-0 text-sm tabular-nums text-muted">{formatNumber(fic.words)}</span>
                </div>
                <p className="mt-0.5 truncate text-sm text-muted">
                  {fic.author} · {fandomText(fic)}
                </p>
                <p className="mt-0.5 truncate text-sm text-muted">
                  {READING_LABEL[fic.reading_status]} · {SITE_LABEL[fic.site]}
                </p>
              </div>
            </li>
          ))}
        </ul>
      )}
      </div>
    </div>
  );
}
