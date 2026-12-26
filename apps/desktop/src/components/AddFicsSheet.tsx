import { useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../api';
import type { ImportOutcome } from '../api/types';
import { errorText } from '../lib/errors';
import { formatNumber, plural } from '../lib/format';
import { isAndroid } from '../lib/platform';
import { useImport } from '../state/ImportContext';
import { Dialog } from './Dialog';
import { Notice } from './Notice';
import { btnPrimary, btnSecondary } from './ui';

// Results are grouped by kind. Each group shows only if it has something in it.
function Results({ results }: { results: ImportOutcome[] }) {
  const { closeSheet } = useImport();
  const [choice, setChoice] = useState<Record<string, 'new' | 'mine'>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const added = results.filter((r): r is Extract<ImportOutcome, { kind: 'added' }> => r.kind === 'added');
  const already = results.filter((r): r is Extract<ImportOutcome, { kind: 'already_here' }> => r.kind === 'already_here');
  const newer = results.filter((r): r is Extract<ImportOutcome, { kind: 'newer_copy' }> => r.kind === 'newer_copy');
  const pdfs = results.filter((r): r is Extract<ImportOutcome, { kind: 'pdf' }> => r.kind === 'pdf');
  const failed = results.filter((r): r is Extract<ImportOutcome, { kind: 'failed' }> => r.kind === 'failed');
  const cut = added.reduce((sum, r) => sum + r.cut, 0);
  const review = added.reduce((sum, r) => sum + r.review, 0);

  const decide = async (token: string, which: 'new' | 'mine') => {
    setBusy(token);
    setError(null);
    try {
      if (which === 'new') await api.useNewerCopy(token);
      else await api.discardNewerCopy(token);
      setChoice((c) => ({ ...c, [token]: which }));
    } catch (e) {
      setError(errorText(e, 'That choice could not be saved. Try again.'));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="flex flex-col gap-6">
      {error && <Notice>{error}</Notice>}
      {added.length > 0 && (
        <section aria-labelledby="res-added">
          <h3 id="res-added" className="text-sm font-medium uppercase tracking-wider text-muted">
            Added
          </h3>
          <p className="mt-2 text-base">
            {plural(added.length, 'fic', 'fics')} added. {plural(cut, 'note', 'notes')} cut, {plural(review, 'part', 'parts')} to review.
          </p>
          <ul className="mt-3 divide-y divide-line">
            {added.map((r) => (
              <li key={`a-${r.fic_id}-${r.title}`} className="py-2 text-sm lg:text-base">
                <span className="font-medium">{r.title}</span>
                <span className="text-muted">
                  {' '}
                  · {formatNumber(r.cut)} cut · {formatNumber(r.review)} to review
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {already.length > 0 && (
        <section aria-labelledby="res-already">
          <h3 id="res-already" className="text-sm font-medium uppercase tracking-wider text-muted">
            Already here
          </h3>
          <ul className="mt-2 divide-y divide-line">
            {already.map((r) => (
              <li key={`h-${r.fic_id}`} className="py-2 text-sm lg:text-base">
                {r.title}
              </li>
            ))}
          </ul>
        </section>
      )}
      {newer.length > 0 && (
        <section aria-labelledby="res-newer">
          <h3 id="res-newer" className="text-sm font-medium uppercase tracking-wider text-muted">
            Other copies of fics you have
          </h3>
          <ul className="mt-2 flex flex-col gap-3">
            {newer.map((r) => {
              const picked = choice[r.token];
              return (
                <li key={r.token} className="rounded-lg border border-line p-4">
                  <p className="font-medium">{r.title}</p>
                  <p className="mt-1 text-sm text-muted lg:text-base">
                    Your copy has {formatNumber(r.old_chapters)} chapters. The new copy has {formatNumber(r.new_chapters)}.
                  </p>
                  {picked ? (
                    <p className="mt-3 text-sm text-mossLight lg:text-base">{picked === 'new' ? 'Using the new copy.' : 'Keeping your copy.'}</p>
                  ) : (
                    <div className="mt-3 flex flex-wrap gap-2">
                      <button type="button" disabled={busy === r.token} onClick={() => decide(r.token, 'new')} className={btnSecondary}>
                        Use the new copy
                      </button>
                      <button type="button" disabled={busy === r.token} onClick={() => decide(r.token, 'mine')} className={btnSecondary}>
                        Keep mine
                      </button>
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        </section>
      )}
      {pdfs.length > 0 && (
        <p className="text-base text-muted">
          {plural(pdfs.length, 'PDF', 'PDFs')} skipped. Reading PDFs comes later.
        </p>
      )}
      {failed.length > 0 && (
        <section aria-labelledby="res-failed">
          <h3 id="res-failed" className="text-sm font-medium uppercase tracking-wider text-muted">
            Not added
          </h3>
          <ul className="mt-2 divide-y divide-line">
            {failed.map((r, i) => (
              <li key={`f-${i}`} className="py-2 text-sm lg:text-base">
                <span className="font-medium">{r.name}</span>
                <span className="block text-muted">{r.reason}</span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {review > 0 && (
        <p>
          <Link
            to="/review"
            onClick={closeSheet}
            className="inline-flex min-h-11 items-center text-mossLight hover:underline"
          >
            Review {formatNumber(review)} {review === 1 ? 'part' : 'parts'}
          </Link>
        </p>
      )}
    </div>
  );
}

// Add fics: choose files or a folder, watch the progress, read the results. Closing it does not stop an import.
export function AddFicsSheet() {
  const { sheetOpen, closeSheet, running, progress, results, error, start, cancel, dismissResults, copying, queued } = useImport();
  const [pickError, setPickError] = useState<string | null>(null);
  const [picking, setPicking] = useState(false);

  const choose = async (kind: 'files' | 'folder') => {
    setPickError(null);
    setPicking(true);
    try {
      const picked = kind === 'files' ? await api.pickFiles() : await api.pickFolder();
      if (picked && picked.length) {
        dismissResults();
        await start(picked);
      }
    } catch (e) {
      setPickError(errorText(e, 'The files could not be chosen. Try again.'));
    } finally {
      setPicking(false);
    }
  };

  const fraction = progress && progress.total > 0 ? Math.round((progress.done / progress.total) * 100) : 0;
  const finishedAll = !running && results !== null;

  return (
    <Dialog open={sheetOpen} onClose={closeSheet} title="Add fics" full={running || (results !== null && results.length > 6)} testId="add-fics">
      {pickError && <Notice className="mb-4">{pickError}</Notice>}
      {error && <Notice className="mb-4">{error}</Notice>}

      {!running && !results && copying !== null && (
        <p className="text-base" aria-live="polite">
          Copying files, {formatNumber(copying)} so far
        </p>
      )}

      {!running && !results && copying === null && (
        <div className="flex flex-col gap-6">
          <p className="text-base text-muted lg:text-base">
            {isAndroid()
              ? 'You can also share an EPUB to Atlas Archive from another app.'
              : 'Files or folders can also be dropped anywhere in this window, a Calibre library folder included.'}
          </p>
          <div className="flex flex-col gap-3 sm:flex-row">
            <button type="button" disabled={picking} onClick={() => choose('files')} className={btnPrimary}>
              Choose files
            </button>
            <button type="button" disabled={picking} onClick={() => choose('folder')} className={btnSecondary}>
              Choose a folder
            </button>
          </div>
        </div>
      )}

      {running && progress && (
        <div className="flex flex-col gap-4">
          <p className="text-xl font-semibold tracking-tight" aria-live="polite">
            {formatNumber(progress.done)} of {formatNumber(progress.total)}
          </p>
          <div
            role="progressbar"
            aria-label="Adding fics"
            aria-valuemin={0}
            aria-valuemax={progress.total}
            aria-valuenow={progress.done}
            className="h-2 w-full overflow-hidden rounded-full bg-field"
          >
            <div className="h-full bg-moss" style={{ width: `${fraction}%` }} />
          </div>
          <p className="truncate text-sm text-muted lg:text-base">{progress.current ?? 'Finishing'}</p>
          {queued > 0 && <p className="text-sm text-muted lg:text-base">{plural(queued, 'more batch', 'more batches')} waiting after this one.</p>}
          <div className="flex flex-col gap-3 pt-2 sm:flex-row">
            <button type="button" onClick={cancel} className={btnSecondary}>
              Cancel
            </button>
            <button type="button" onClick={closeSheet} className={btnSecondary}>
              Keep adding in the background
            </button>
          </div>
        </div>
      )}

      {finishedAll && results && (
        <div className="flex flex-col gap-6">
          <Results results={results} />
          <div className="flex justify-end">
            <button
              type="button"
              onClick={() => {
                dismissResults();
                closeSheet();
              }}
              className={btnPrimary}
            >
              Done
            </button>
          </div>
        </div>
      )}
    </Dialog>
  );
}
