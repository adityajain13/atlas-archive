import { useEffect, useMemo, useRef, type CSSProperties, type MouseEvent } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { Cover } from '../components/Cover';
import { Loading } from '../components/Loading';
import { Notice } from '../components/Notice';
import { SyncLink } from '../components/SyncLink';
import { btnLinkText, btnPrimary, btnSecondary } from '../components/ui';
import type { FicSummary, ReadingStatus } from '../api/types';
import { formatNumber, plural } from '../lib/format';
import { openWithCover } from '../lib/motion';
import { isAndroid } from '../lib/platform';
import { useColumns } from '../lib/useColumns';
import { useRestoreScroll } from '../lib/useRestoreScroll';
import { sortFics } from '../lib/sortFics';
import { useImport } from '../state/ImportContext';
import { useLibrary } from '../state/LibraryContext';

const COVER_MIN = 140;
const GAP = 16;
const SHELVES: { status: ReadingStatus; title: string }[] = [
  { status: 'reading', title: 'Reading' },
  { status: 'to_read', title: 'To read' },
  { status: 'read', title: 'Read' },
];

// The Reading shelf is in the order it was last read, newest first. A fic never opened goes last.
function byLastRead(a: FicSummary, b: FicSummary): number {
  if (a.last_read_at === b.last_read_at) return a.id - b.id;
  if (a.last_read_at === null) return 1;
  if (b.last_read_at === null) return -1;
  return a.last_read_at < b.last_read_at ? 1 : -1;
}

// The covers seen since the app started. One that is not here lands on the shelf: all of them at the first look, and
// later only a fic that is new.
const landed = new Set<number>();

// The first two rows of covers. Each shelf has room for as many as fit in two rows.
function Shelf({ title, status, list }: { title: string; status: ReadingStatus; list: FicSummary[] }) {
  const ref = useRef<HTMLDivElement>(null);
  const cols = useColumns(ref, COVER_MIN, GAP);
  const limit = cols * 2;
  const shown = list.slice(0, limit);
  const headingId = `shelf-${status}`;
  const navigate = useNavigate();

  // Which covers land is settled at a cover's first render, so that a later render does not stop it halfway.
  const landing = useRef(new Map<number, boolean>());
  for (const f of shown) if (!landing.current.has(f.id)) landing.current.set(f.id, !landed.has(f.id));
  useEffect(() => {
    for (const f of shown) landed.add(f.id);
  });

  const open = (e: MouseEvent<HTMLAnchorElement>, id: number) => {
    if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    if (openWithCover(e.currentTarget.querySelector<HTMLElement>('img, [role="img"]'), () => navigate(`/fic/${id}`))) e.preventDefault();
  };

  return (
    <section aria-labelledby={headingId} className="mt-10 first:mt-0">
      <h2 id={headingId} className="flex items-baseline gap-3 text-lg font-semibold tracking-tight lg:text-xl">
        {title}
        <span className="text-sm font-normal text-muted lg:text-base">{plural(list.length, 'fic', 'fics')}</span>
      </h2>
      {/* The grid is always here, so its width is measured before the first cover arrives. */}
      <div
        ref={ref}
        className="mt-4 grid"
        style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`, gap: `${GAP}px` }}
      >
        {shown.map((fic, i) => (
          <Link
            key={fic.id}
            to={`/fic/${fic.id}`}
            onClick={(e) => open(e, fic.id)}
            // The place on the shelf sets when the cover lands.
            style={{ '--i': Math.min(i, 14) } as CSSProperties}
            className={`cover-lift relative block rounded-lg focus-visible:outline-offset-4 ${landing.current.get(fic.id) ? 'cover-land' : ''}`}
          >
            <Cover fic={fic} />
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
        ))}
      </div>
      {list.length > limit && (
        <Link to={`/all?reading=${status}`} className={`${btnLinkText} mt-3`}>
          Show all {formatNumber(list.length)}
        </Link>
      )}
    </section>
  );
}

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

  const shelves = useMemo(() => {
    if (!fics) return null;
    const active = fics.filter((f) => !f.removed);
    return SHELVES.map((s) => ({
      ...s,
      list:
        s.status === 'reading'
          ? active.filter((f) => f.reading_status === 'reading').sort(byLastRead)
          : sortFics(
              active.filter((f) => f.reading_status === s.status),
              'title',
              'asc',
            ),
    }));
  }, [fics]);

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
  const newFics = (fics ?? []).filter((f) => !f.removed && f.new_chapters > 0).length;
  return (
    <div>
      <header className="mb-8">
        <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Library</h1>
        <p className="mt-2 text-sm text-muted lg:text-base">
          {plural(count, 'fic', 'fics')}
          {reviewCount > 0 && <> · {plural(reviewCount, 'part', 'parts')} to review</>}
        </p>
        <div className="mt-1">
          <SyncLink />
        </div>
      </header>
      {error && <Notice className="mb-6">{error}</Notice>}
      {newFics > 0 && (
        <p className="-mt-4 mb-8 text-sm text-mossLight lg:text-base">
          <Link to="/all?new=1" className="hover:underline">
            New chapters in {plural(newFics, 'fic', 'fics')}
          </Link>
        </p>
      )}
      {shelves.filter((s) => s.list.length > 0).map((s) => (
        <Shelf key={s.status} title={s.title} status={s.status} list={s.list} />
      ))}
    </div>
  );
}
