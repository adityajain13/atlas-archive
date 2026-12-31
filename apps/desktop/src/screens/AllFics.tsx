import { useDeferredValue, useEffect, useMemo, useRef, useState, type MouseEvent } from 'react';
import { Link, useSearchParams, useNavigate } from 'react-router-dom';
import type { FicSummary } from '../api/types';
import { Check } from '../components/Check';
import { FadeRow } from '../components/FadeRow';
import { Loading } from '../components/Loading';
import { Notice } from '../components/Notice';
import { ManyPicker, Picker } from '../components/Picker';
import { SelectedFics } from '../components/SelectedFics';
import { btnLinkText, btnPrimary, btnSecondary, chipCls, selectCls } from '../components/ui';
import { registerBack } from '../lib/backStack';
import { FIC_STATUS_LABEL, READING_LABEL, SITE_LABEL } from '../lib/labels';
import { formatNumber, plural } from '../lib/format';
import { firstDirection, type SortDir, type SortKey } from '../lib/sortFics';
import { applyFilters, hasActiveFilter, LENGTHS, pairingsIn, parseFilters, READING, serializeFilters, SITES, STORY, type Filters } from '../lib/filters';
import { seriesKey } from '../lib/series';
import { NO_SHELF, shelfNames } from '../lib/shelves';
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
      {/* On a phone the link covers its whole row (the row is its containing block), under the checkbox. */}
      <Link to={`/fic/${fic.id}`} title={fic.title} className="min-w-0 truncate font-medium text-text hover:underline max-lg:after:absolute max-lg:after:inset-0 max-lg:after:content-['']">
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
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const filters = useMemo(() => parseFilters(params), [params]);
  const deferredQ = useDeferredValue(filters.q);
  const [selected, setSelected] = useState<Set<number>>(() => new Set());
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
    for (const f of list) for (const x of f.fandoms) fandomMap.set(x.id, x.name);
    return {
      fandoms: [...fandomMap.entries()].sort((a, b) => a[1].localeCompare(b[1], 'en', { sensitivity: 'base' })),
      pairings: pairingsIn(list, filters.fandom),
      shelves: shelfNames(list),
    };
  }, [fics, filters.fandom]);

  // A pairing that the chosen fandoms do not have would only empty the list, so it is let go.
  const pickFandoms = (fandom: string[]) => {
    const has = new Set(pairingsIn(fics ?? [], fandom));
    update({ fandom, pairing: filters.pairing.filter((p) => p === 'none' || has.has(p)) });
  };
  const fandomChoices = options.fandoms.map(([id, name]) => ({ value: String(id), label: name }));
  const pairingChoices = [{ value: 'none', label: 'No pairing' }, ...options.pairings.map((p) => ({ value: p, label: p }))];

  const shelfChoices = [{ value: NO_SHELF, label: 'On no shelf' }, ...options.shelves.map((s) => ({ value: s, label: s }))];
  const seriesName = fics?.flatMap((f) => f.series).find((s) => seriesKey(s) === filters.series)?.name ?? 'Series';

  // Each filter that is on, by name, with what taking it off does.
  const chips: { key: string; label: string; off: () => void }[] = [
    ...filters.fandom.map((v) => ({ key: `f${v}`, label: fandomChoices.find((c) => c.value === v)?.label ?? 'Fandom', off: () => pickFandoms(filters.fandom.filter((x) => x !== v)) })),
    ...filters.pairing.map((v) => ({ key: `p${v}`, label: v === 'none' ? 'No pairing' : v, off: () => update({ pairing: filters.pairing.filter((x) => x !== v) }) })),
    ...READING.filter((c) => filters.reading.includes(c.value)).map((c) => ({ key: `r${c.value}`, label: c.label, off: () => update({ reading: filters.reading.filter((x) => x !== c.value) }) })),
    ...LENGTHS.filter((c) => filters.length.includes(c.value)).map((c) => ({ key: `l${c.value}`, label: c.label, off: () => update({ length: filters.length.filter((x) => x !== c.value) }) })),
    ...STORY.filter((c) => filters.story.includes(c.value)).map((c) => ({ key: `s${c.value}`, label: c.label, off: () => update({ story: filters.story.filter((x) => x !== c.value) }) })),
    ...(filters.news ? [{ key: 'new', label: 'New chapters', off: () => update({ news: false }) }] : []),
    ...SITES.filter((c) => filters.site.includes(c.value)).map((c) => ({ key: `w${c.value}`, label: c.label, off: () => update({ site: filters.site.filter((x) => x !== c.value) }) })),
    ...filters.shelf.map((v) => ({ key: `h${v}`, label: v === NO_SHELF ? 'On no shelf' : v, off: () => update({ shelf: filters.shelf.filter((x) => x !== v) }) })),
    ...(filters.series ? [{ key: 'series', label: seriesName, off: () => update({ series: null }) }] : []),
    ...(filters.removed ? [{ key: 'removed', label: 'Removed', off: () => update({ removed: false }) }] : []),
  ];

  const rows = useMemo(() => {
    if (!fics) return [];
    return applyFilters(fics, { ...filters, q: deferredQ });
  }, [fics, filters, deferredQ]);

  // Only the rows near the screen are drawn; the rest of the height is spacers.
  const [first, last] = useWindowRange(rows.length, desktop ? TABLE_ROW : LIST_ITEM, resultsRef);
  const shown = rows.slice(first, last);

  const sortBy = (key: SortKey) => {
    if (filters.sort === key) update({ sort: key, dir: filters.dir === 'asc' ? 'desc' : 'asc' });
    else update({ sort: key, dir: firstDirection(key) });
  };

  const ariaSort = (key: SortKey): 'ascending' | 'descending' | 'none' => {
    if (filters.sort !== key) return 'none';
    return filters.dir === 'asc' ? 'ascending' : 'descending';
  };

  // In the table a click anywhere on a row opens the fic. The title stays a link, and a click with text marked is no click.
  const openRow = (e: MouseEvent, id: number) => {
    if ((e.target as Element).closest('a, button, input, label') || window.getSelection()?.toString()) return;
    navigate(`/fic/${id}`);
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
    <Picker
      label="Sort by"
      prefix="Sort: "
      value={filters.sort}
      onChange={(sort) => update({ sort, dir: firstDirection(sort) })}
      choices={COLUMNS.map((c) => ({ value: c.key, label: SORT_LABEL[c.key] }))}
    />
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
          <Link to={`/search${filters.q.trim() ? `?${new URLSearchParams({ q: filters.q.trim() })}` : ''}`} className={`${btnLinkText} max-w-full`}>
            <span className="truncate">{filters.q.trim() ? `Search the text of every fic for "${filters.q.trim()}"` : 'Search the text of every fic'}</span>
          </Link>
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
          Filters{chips.length > 0 ? `, ${chips.length} on` : ''}
        </button>
      </div>
      <div id="fic-filters" role="group" aria-label="Filters" className={`${filtersOpen ? 'flex' : 'hidden'} mt-3 flex-wrap items-center gap-2 lg:mt-6 lg:flex`}>
        <ManyPicker label="Fandom" any="All fandoms" many="fandoms" values={filters.fandom} onChange={pickFandoms} choices={fandomChoices} className="!max-w-[11rem] min-[1800px]:!max-w-[18rem]" />
        <ManyPicker label="Pairing" any="All pairings" many="pairings" values={filters.pairing} onChange={(pairing) => update({ pairing })} choices={pairingChoices} className="!max-w-[11rem] min-[1800px]:!max-w-[18rem]" />
        <ManyPicker label="Reading status" any="Any reading status" many="statuses" values={filters.reading} onChange={(reading) => update({ reading })} choices={READING} />
        <ManyPicker label="Length" any="Any length" many="lengths" values={filters.length} onChange={(length) => update({ length })} choices={LENGTHS} />
        <ManyPicker label="Story" any="Any story" many="story states" values={filters.story} onChange={(story) => update({ story })} choices={STORY} />
        <button
          type="button"
          aria-pressed={filters.news}
          onClick={() => update({ news: !filters.news })}
          className={`${selectCls} px-3 ${filters.news ? 'border-moss text-mossLight' : ''}`}
        >
          New chapters
        </button>
        <ManyPicker label="Site" any="Any site" many="sites" values={filters.site} onChange={(site) => update({ site })} choices={SITES} />
        {options.shelves.length > 0 && <ManyPicker label="Shelf" any="Any shelf" many="shelves" values={filters.shelf} onChange={(shelf) => update({ shelf })} choices={shelfChoices} className="!max-w-[11rem]" />}
        <button type="button" aria-pressed={filters.removed} onClick={() => update({ removed: !filters.removed })} className={chipCls}>
          Removed
        </button>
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
        {active && (
          <div className="flex w-full min-w-0 items-center gap-2 lg:w-auto lg:flex-1">
            {/* The padding keeps the ring of a focused chip inside the scrolling line. */}
            <FadeRow label="Filters that are on" className="-m-1 p-1">
              {chips.map((c) => (
                <button
                  key={c.key}
                  type="button"
                  aria-label={`Take off the filter ${c.label}`}
                  onClick={c.off}
                  className="relative inline-flex min-h-9 max-w-[16rem] shrink-0 items-center gap-2 rounded-full border border-mossEdge bg-mossDeep px-3 text-sm text-mossLight after:absolute after:-inset-y-1 after:inset-x-0 hover:border-moss"
                >
                  <span className="min-w-0 truncate">{c.label}</span>
                  <svg viewBox="0 0 14 14" width="10" height="10" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true" className="shrink-0">
                    <path d="m2 2 10 10M12 2 2 12" />
                  </svg>
                </button>
              ))}
            </FadeRow>
            <button type="button" aria-label="Clear filters" onClick={clear} className="inline-flex min-h-9 shrink-0 items-center rounded-lg px-2 text-sm text-mossLight hover:underline">
              Clear
            </button>
          </div>
        )}
      </div>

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
              <col className="w-[13%] min-[1800px]:w-[11%]" />
              <col className="w-[14%] min-[1800px]:w-[16%]" />
              <col className="w-[14%] min-[1800px]:w-[20%]" />
              <col className="w-[110px]" />
              <col className="w-[130px]" />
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
                <tr key={fic.id} aria-rowindex={first + i + 2} onClick={(e) => openRow(e, fic.id)} className="h-[52px] cursor-pointer border-b border-line last:border-b-0 [&:hover>td]:bg-lineSoft">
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
            <li key={fic.id} style={{ height: LIST_ITEM }} className="relative flex items-center gap-2 px-2 active:bg-line/60">
              <span className="relative z-10 inline-flex">
                <Check label={`Select ${fic.title}`} checked={selected.has(fic.id)} onChange={() => toggle(fic.id)} />
              </span>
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
      <SelectedFics open={selected.size > 0} selected={selected} onSelect={(ids) => setSelected(new Set(ids))} onClose={() => setSelected(new Set())} />
    </div>
  );
}
