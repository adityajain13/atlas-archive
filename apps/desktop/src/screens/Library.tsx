import { useEffect, useMemo, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { PickForMe } from '../components/library/PickForMe';
import { RenameShelf } from '../components/library/RenameShelf';
import { Shelf, type Picking } from '../components/library/Shelf';
import { Loading } from '../components/Loading';
import { Notice } from '../components/Notice';
import { Picker } from '../components/Picker';
import { SelectedFics } from '../components/SelectedFics';
import { SyncLink } from '../components/SyncLink';
import { btnLinkText, btnPrimary, btnSecondary, chipCls } from '../components/ui';
import { plural } from '../lib/format';
import { isAndroid } from '../lib/platform';
import { isStrings, isWords, recall, remember } from '../lib/remember';
import { GROUPINGS, isGrouping, SHELF_ORDERS, shelfNames, shelfOrder, shelvesOf, type Grouping } from '../lib/shelves';
import { usePicks } from '../lib/usePicks';
import { useRestoreScroll } from '../lib/useRestoreScroll';
import { useImport } from '../state/ImportContext';
import { useLibrary } from '../state/LibraryContext';

// What is remembered on this device: how the Library is grouped, the folded shelves, and how each is sorted.
const GROUPED = 'atlas-library-grouping';
const FOLDED = 'atlas-library-folded';
const SORTED = 'atlas-library-sorts';
const ORDERED = 'atlas-library-order';

function Welcome() {
  const { openSheet } = useImport();
  return (
    <section className="mx-auto mt-12 max-w-md text-center lg:mt-20">
      <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Welcome to Fanfiction Archive</h1>
      <p className="mt-4 text-base text-muted lg:text-lg">
        {isAndroid()
          ? 'Paste a link from AO3 or FF.net, or add EPUB files. You can also share either one to this app.'
          : 'Paste a link from AO3 or FF.net, or add EPUB files. Files or folders can be dropped anywhere in this window, a Calibre library folder included.'}
      </p>
      <div className="mt-8">
        <button type="button" onClick={openSheet} className={btnPrimary}>
          Add fics
        </button>
      </div>
      <div className="mt-6">
        <SyncLink />
      </div>
    </section>
  );
}

export function Library() {
  const { fics, error, reload, reviewCount } = useLibrary();
  const ready = fics !== null;
  useRestoreScroll(ready);

  const [by, setBy] = useState<Grouping>(() => recall(GROUPED, 'status', isGrouping));
  const [folded, setFolded] = useState<string[]>(() => recall(FOLDED, [], isStrings));
  const [sorts, setSorts] = useState<Record<string, string>>(() => recall(SORTED, {}, isWords));
  const [orders, setOrders] = useState<Record<string, string>>(() => recall(ORDERED, {}, isWords));
  const [renaming, setRenaming] = useState<string | null>(null);
  const [choosing, setChoosing] = useState(false);
  useEffect(() => remember(GROUPED, by), [by]);
  useEffect(() => remember(FOLDED, folded), [folded]);
  useEffect(() => remember(SORTED, sorts), [sorts]);
  useEffect(() => remember(ORDERED, orders), [orders]);
  const order = shelfOrder(by, orders);

  const shelves = useMemo(() => (fics ? shelvesOf(fics, by, sorts, order) : null), [fics, by, sorts, order]);
  const own = useMemo(() => shelfNames(fics ?? []), [fics]);

  const shown = useRef(new Map<string, number[]>());
  const { picked, pick, clear, set } = usePicks<number>(() => (shelves ?? []).flatMap((x) => shown.current.get(x.key) ?? []));
  const [begun, setBegun] = useState(false);
  const picking: Picking = {
    on: begun || picked.size > 0,
    picked,
    pick,
    shows: (shelf, ids) => void shown.current.set(shelf, ids),
  };
  const stop = () => {
    setBegun(false);
    clear();
  };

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
  if (!fics || !shelves) return <Loading label="Loading the library" />;
  if (fics.every((f) => f.removed)) return <Welcome />;

  const count = fics.filter((f) => !f.removed).length;
  const newFics = fics.filter((f) => !f.removed && f.new_chapters > 0).length;
  const keys = shelves.map((s) => s.key);
  const allFolded = keys.every((k) => folded.includes(k));
  return (
    <div>
      <header className="mb-6">
        <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-3">
          <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Library</h1>
          <button type="button" onClick={() => setChoosing(true)} className={btnSecondary}>
            Pick for me
          </button>
        </div>
        <p className="mt-2 text-sm text-muted lg:text-base">
          {plural(count, 'fic', 'fics')}
          {reviewCount > 0 && <> · {plural(reviewCount, 'part', 'parts')} to review</>}
        </p>
        <div className="mt-1 flex items-center justify-between gap-4">
          <SyncLink />
          <span className="ml-auto flex shrink-0 gap-5">
          {shelves.length > 1 && (
            <button type="button" onClick={() => setFolded(allFolded ? folded.filter((k) => !keys.includes(k)) : [...new Set([...folded, ...keys])])} className={btnLinkText}>
              {allFolded ? 'Open all' : 'Fold all'}
            </button>
          )}
            {!picking.on && (
              <button type="button" onClick={() => setBegun(true)} className={btnLinkText}>
                Select
              </button>
            )}
          </span>
        </div>
        <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
          <div role="group" aria-label="Shelves by" className="flex flex-wrap gap-2">
            {GROUPINGS.map((g) => (
              <button key={g.value} type="button" aria-pressed={by === g.value} onClick={() => setBy(g.value)} className={chipCls}>
                {g.label}
              </button>
            ))}
          </div>
          {by !== 'status' && shelves.length > 2 && (
            <Picker label="Order of the shelves" prefix="Shelves: " value={order} onChange={(o) => setOrders({ ...orders, [by]: o })} choices={SHELF_ORDERS} />
          )}
        </div>
      </header>
      {error && <Notice className="mb-6">{error}</Notice>}
      {newFics > 0 && (
        <p className="mb-6 text-sm text-mossLight lg:text-base">
          <Link to="/all?new=1" className="hover:underline">
            New chapters in {plural(newFics, 'fic', 'fics')}
          </Link>
        </p>
      )}
      {by === 'mine' && own.length === 0 && (
        <p className="mb-6 max-w-2xl rounded-2xl border border-line bg-surface p-6 text-base">You have no shelves of your own yet. Select some fics, press Shelves, and give the shelf a name. A fic can stand on several.</p>
      )}
      {/* A shelf keeps its own state, so the shelves of another grouping are new ones. */}
      <div key={by}>
        {shelves.map((s) => (
          <Shelf
            key={s.key}
            shelf={s}
            rows={by === 'status' ? 2 : 1}
            folded={folded.includes(s.key)}
            onFold={() => setFolded(folded.includes(s.key) ? folded.filter((k) => k !== s.key) : [...folded, s.key])}
            onSort={(sort) => setSorts({ ...sorts, [s.key]: sort })}
            onRename={s.own === undefined ? undefined : () => setRenaming(s.own ?? null)}
            picking={picking}
          />
        ))}
      </div>
      <RenameShelf shelf={renaming} taken={own} onClose={() => setRenaming(null)} />
      <PickForMe open={choosing} fics={fics} onClose={() => setChoosing(false)} />
      <SelectedFics
        open={picking.on}
        selected={picked}
        onSelect={(ids) => {
          set(ids);
          if (ids.length === 0) setBegun(false);
        }}
        onClose={stop}
      />
    </div>
  );
}
