import { Link } from 'react-router-dom';
import type { nextInSeries } from '../../lib/series';
import type { ReaderNotice } from '../../lib/reader/useNotice';
import { btnPrimary } from '../ui';

const COLOURS = { background: 'var(--r-raised)', color: 'var(--r-text)', borderColor: 'var(--r-muted)' };

export function NoticeLine({ notice, onClose }: { notice: ReaderNotice; onClose: () => void }) {
  return (
    <div role="status" className="reader-bar absolute bottom-24 left-1/2 z-40 flex max-w-[90%] -translate-x-1/2 items-center gap-3 rounded-lg border px-4 py-2 text-sm font-sans" style={COLOURS}>
      <span>{notice.text}</span>
      {notice.undo && (
        <button
          type="button"
          onClick={() => {
            notice.undo?.();
            onClose();
          }}
          className="inline-flex min-h-11 items-center px-2"
          style={{ color: 'var(--r-link)' }}
        >
          Undo
        </button>
      )}
    </div>
  );
}

// Another device is at another place in this fic: which of the two it is to be.
export function OtherPlace({ text, onGo, onStay }: { text: string; onGo: () => void; onStay: () => void }) {
  return (
    <div role="region" aria-label="Another device" className="reader-bar absolute inset-x-0 bottom-0 z-40 flex flex-wrap items-center justify-between gap-3 border-t px-4 py-3 font-sans text-sm" style={COLOURS}>
      <span className="min-w-0 max-w-full truncate">{text}</span>
      <div className="flex gap-2">
        <button type="button" className={btnPrimary} onClick={onGo}>
          Go there
        </button>
        <button type="button" className="inline-flex min-h-11 items-center rounded-lg border px-4" style={{ borderColor: 'var(--r-muted)', color: 'var(--r-text)' }} onClick={onStay}>
          Stay here
        </button>
      </div>
    </div>
  );
}

// What stands after the last chapter.
export function EndNote({ justRead, ongoing, next }: { justRead: boolean; ongoing: boolean; next: ReturnType<typeof nextInSeries> }) {
  return (
    <footer className="flex flex-col gap-3 border-t pt-8" style={{ borderColor: 'var(--r-muted)' }}>
        <p className="text-lg font-semibold">The end</p>
        {justRead && <p className="text-sm" style={{ color: 'var(--r-muted)' }}>Marked as read</p>}
        {ongoing && <p className="text-sm" style={{ color: 'var(--r-muted)' }}>This fic is not finished yet</p>}
        {next && (
          <p className="text-base">
            Next in {next.series.name}: part {next.series.part}, <span className="font-semibold">{next.fic.title}</span>
            {next.missing && <span style={{ color: 'var(--r-muted)' }}>. The part before it is not in your library.</span>}
          </p>
        )}
        <div className="flex flex-wrap gap-2">
          {next && (
            <Link to={`/read/${next.fic.id}`} replace className="inline-flex min-h-11 items-center rounded-lg border px-4 text-sm font-semibold" style={{ borderColor: 'var(--r-text)', color: 'var(--r-text)' }}>
              Read the next part
            </Link>
          )}
          <Link to="/library" className="inline-flex min-h-11 items-center rounded-lg border px-4 text-sm" style={{ borderColor: 'var(--r-muted)', color: 'var(--r-text)' }}>
            Back to the library
          </Link>
        </div>
      </footer>
  );
}
