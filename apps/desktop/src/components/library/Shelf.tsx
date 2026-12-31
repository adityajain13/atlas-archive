import { useEffect, useId, useRef, useState, type CSSProperties, type MouseEvent, type PointerEvent } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { formatNumber } from '../../lib/format';
import { openWithCover } from '../../lib/motion';
import { isAndroid } from '../../lib/platform';
import { SHELF_SORTS, type ShelfOf, type ShelfSort } from '../../lib/shelves';
import { useColumns } from '../../lib/useColumns';
import { Cover } from '../Cover';
import { Picker } from '../Picker';
import { btnLinkText } from '../ui';

const COVER_MIN = 140;
const GAP = 16;

// The covers seen since the app started. One that is not here lands on the shelf: all of them at the first look, and
// later only a fic that is new.
const landed = new Set<number>();

// Covers picked to be changed together. `on` says that picking has begun, with or without a cover picked yet.
export interface Picking {
  on: boolean;
  picked: ReadonlySet<number>;
  pick: (id: number, run: boolean) => void;
  // The covers a shelf shows, for a run with Shift.
  shows: (shelf: string, ids: number[]) => void;
}

// How long a finger rests on a cover before it is picked.
const HOLD_MS = 450;

interface ShelfProps {
  shelf: ShelfOf;
  // Rows of covers before "Show all".
  rows: number;
  folded: boolean;
  onFold: () => void;
  onSort: (sort: ShelfSort) => void;
  onRename?: () => void;
  picking: Picking;
}

// One shelf: its name, which folds it, how it is sorted, and as many covers as fit in its rows.
export function Shelf({ shelf, rows, folded, onFold, onSort, onRename, picking }: ShelfProps) {
  const headingId = useId();
  const { shows } = picking;
  // What a folded shelf holds cannot be picked in a run.
  useEffect(() => {
    if (folded) shows(shelf.key, []);
  });
  return (
    <section aria-labelledby={headingId} className="mt-8 first:mt-0">
      <div className="flex items-center gap-3">
        <h2 className="min-w-0 flex-1">
          <button type="button" aria-expanded={!folded} onClick={onFold} className="group flex min-h-11 max-w-full items-center gap-3 rounded-lg text-left">
            <svg viewBox="0 0 12 12" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={`shrink-0 text-muted transition-transform group-hover:text-text motion-reduce:transition-none ${folded ? '-rotate-90' : ''}`}>
              <path d="M2.5 4.5 6 8l3.5-3.5" />
            </svg>
            <span id={headingId} className="min-w-0 truncate text-lg font-semibold tracking-tight lg:text-xl">
              {shelf.title}
            </span>
            <span className="shrink-0 text-sm text-muted lg:text-base">
              {formatNumber(shelf.list.length)}
              <span className="max-sm:sr-only"> {shelf.list.length === 1 ? 'fic' : 'fics'}</span>
            </span>
          </button>
        </h2>
        {onRename && !folded && (
          <button type="button" aria-label={`Edit the shelf ${shelf.title}`} onClick={onRename} className={`${btnLinkText} shrink-0 !px-2`}>
            Edit
          </button>
        )}
        {!folded && shelf.list.length > 1 && (
          <Picker label={`Sort ${shelf.title}`} value={shelf.sort} onChange={onSort} choices={SHELF_SORTS} className="shrink-0 !gap-2 !border-transparent !bg-transparent !px-2 !text-sm !text-muted hover:!text-text lg:!text-base" />
        )}
      </div>
      {!folded && <Covers shelf={shelf} rows={rows} picking={picking} />}
    </section>
  );
}

function Covers({ shelf: { key, list, all }, rows, picking }: { shelf: ShelfOf; rows: number; picking: Picking }) {
  const ref = useRef<HTMLDivElement>(null);
  const cols = useColumns(ref, COVER_MIN, GAP);
  const [everything, setEverything] = useState(false);
  const limit = cols * rows;
  const shown = everything ? list : list.slice(0, limit);
  const navigate = useNavigate();

  // Which covers land is settled at a cover's first render, so that a later render does not stop it halfway.
  const landing = useRef(new Map<number, boolean>());
  for (const f of shown) if (!landing.current.has(f.id)) landing.current.set(f.id, !landed.has(f.id));
  useEffect(() => {
    for (const f of shown) landed.add(f.id);
    picking.shows(
      key,
      shown.map((f) => f.id),
    );
  });

  // A finger held still on a cover picks it. The click that follows the finger's release is not a second press.
  const hold = useRef<{ timer: ReturnType<typeof setTimeout>; x: number; y: number } | null>(null);
  const held = useRef(false);
  const letGo = () => {
    if (hold.current) clearTimeout(hold.current.timer);
    hold.current = null;
  };
  useEffect(() => letGo, []);
  const press = (e: PointerEvent, id: number) => {
    held.current = false;
    letGo();
    if (e.pointerType === 'mouse' || !e.isPrimary) return;
    const timer = setTimeout(() => {
      hold.current = null;
      held.current = true;
      picking.pick(id, false);
    }, HOLD_MS);
    hold.current = { timer, x: e.clientX, y: e.clientY };
  };
  const move = (e: PointerEvent) => {
    if (hold.current && Math.hypot(e.clientX - hold.current.x, e.clientY - hold.current.y) > 10) letGo();
  };

  const open = (e: MouseEvent<HTMLAnchorElement>, id: number) => {
    if (held.current) {
      held.current = false;
      e.preventDefault();
      return;
    }
    // Ctrl and a press begin picking, as in a folder of files.
    if (picking.on || e.ctrlKey || e.metaKey) {
      e.preventDefault();
      picking.pick(id, e.shiftKey);
      return;
    }
    if (e.button !== 0 || e.shiftKey || e.altKey) return;
    if (openWithCover(e.currentTarget.querySelector<HTMLElement>('img, [role="img"]'), () => navigate(`/fic/${id}`))) e.preventDefault();
  };

  return (
    <>
      {/* The grid is always here, so its width is measured before the first cover arrives. */}
      <div
        ref={ref}
        className="mt-3 grid"
        style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`, gap: `${GAP}px` }}
      >
        {shown.map((fic, i) => (
          <div
            key={fic.id}
            // The place on the shelf sets when the cover lands.
            style={{ '--i': Math.min(i, 14) } as CSSProperties}
            className={`cover-lift group relative ${landing.current.get(fic.id) ? 'cover-land' : ''}`}
          >
            <Link
              to={`/fic/${fic.id}`}
              draggable={false}
              onClick={(e) => open(e, fic.id)}
              onPointerDown={(e) => press(e, fic.id)}
              onPointerMove={move}
              onPointerUp={letGo}
              onPointerCancel={letGo}
              // The phone's own menu for a held link would come over the pick.
              onContextMenu={(e) => {
                if (hold.current || held.current || isAndroid()) e.preventDefault();
              }}
              className={`no-callout relative block rounded-lg focus-visible:outline-offset-4 ${picking.picked.has(fic.id) ? 'cover-picked' : ''}`}
            >
              <Cover fic={fic} />
              {/* The box to pick the cover comes in the same corner. */}
              {fic.series[0] && !picking.on && (
                <span title={fic.series[0].name} className="absolute bottom-3 right-2 rounded-full bg-ink/80 px-2 py-0.5 text-xs text-text transition-opacity group-focus-within:opacity-0 group-hover:opacity-0">
                  Part {fic.series[0].part}
                </span>
              )}
              {(fic.new_chapters > 0 || fic.review_count > 0) && (
                // New chapters come first, then the review count; both stay in the link's name.
                <span className="absolute -top-2 right-2 flex gap-1">
                  {fic.new_chapters > 0 && (
                    <span className="rounded-full border border-mossEdge bg-mossDeep px-2 py-0.5 text-xs text-mossLight">
                      {formatNumber(fic.new_chapters)} new
                    </span>
                  )}
                  {fic.review_count > 0 && (
                    <span className="rounded-full border border-mossEdge bg-mossDeep px-2 py-0.5 text-xs text-mossLight">
                      {formatNumber(fic.review_count)} to review
                    </span>
                  )}
                </span>
              )}
            </Link>
            <label
              className={`absolute bottom-1 right-0 flex h-11 w-11 cursor-pointer items-center justify-center ${picking.on ? '' : 'cover-check'}`}
            >
              <input
                type="checkbox"
                aria-label={`Select ${fic.title}`}
                checked={picking.picked.has(fic.id)}
                onChange={(e) => picking.pick(fic.id, (e.nativeEvent as unknown as globalThis.MouseEvent).shiftKey === true)}
                className="atlas-check shadow-lg shadow-ink"
              />
            </label>
          </div>
        ))}
      </div>
      {list.length > limit &&
        (all ? (
          <Link to={all} className={`${btnLinkText} mt-3`}>
            Show all {formatNumber(list.length)}
          </Link>
        ) : (
          <button type="button" onClick={() => setEverything(!everything)} className={`${btnLinkText} mt-3`}>
            {everything ? 'Show fewer' : `Show all ${formatNumber(list.length)}`}
          </button>
        ))}
    </>
  );
}
