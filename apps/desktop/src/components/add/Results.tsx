import { useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../../api';
import type { ImportOutcome } from '../../api/types';
import { errorText } from '../../lib/errors';
import { formatNumber, plural } from '../../lib/format';
import { useImport } from '../../state/ImportContext';
import { Notice } from '../Notice';
import { btnSecondary } from '../ui';

// Results of files are grouped by kind. Each group shows only if it has something in it.
export function Results({ results }: { results: ImportOutcome[] }) {
  const { closeSheet } = useImport();
  const [choice, setChoice] = useState<Record<string, 'new' | 'mine'>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const added = results.filter((r): r is Extract<ImportOutcome, { kind: 'added' }> => r.kind === 'added');
  const already = results.filter((r): r is Extract<ImportOutcome, { kind: 'already_here' }> => r.kind === 'already_here');
  const newer = results.filter((r): r is Extract<ImportOutcome, { kind: 'newer_copy' }> => r.kind === 'newer_copy');
  const pdfQueued = results.filter((r): r is Extract<ImportOutcome, { kind: 'pdf_queued' }> => r.kind === 'pdf_queued');
  const pdfHere = results.filter((r): r is Extract<ImportOutcome, { kind: 'pdf_here' }> => r.kind === 'pdf_here');
  const pdfNoLink = results.filter((r): r is Extract<ImportOutcome, { kind: 'pdf_no_link' }> => r.kind === 'pdf_no_link');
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
      {pdfQueued.length + pdfHere.length + pdfNoLink.length > 0 && (
        <section aria-labelledby="res-pdfs" className="flex flex-col gap-3">
          <h3 id="res-pdfs" className="text-sm font-medium uppercase tracking-wider text-muted">
            PDFs
          </h3>
          <p className="text-base">
            {plural(pdfQueued.length + pdfHere.length + pdfNoLink.length, 'PDF', 'PDFs')}.
            {pdfQueued.length > 0 && ' The app is getting a fresh copy of each one.'}
            {pdfHere.length > 0 && ` ${formatNumber(pdfHere.length)} ${pdfHere.length === 1 ? 'was' : 'were'} already in your library.`}
            {pdfNoLink.length > 0 && ` ${formatNumber(pdfNoLink.length)} ${pdfNoLink.length === 1 ? 'has' : 'have'} no link: choose below.`}
          </p>
        </section>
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
          <Link to="/review" onClick={closeSheet} className="inline-flex min-h-11 items-center text-mossLight hover:underline">
            Review {formatNumber(review)} {review === 1 ? 'part' : 'parts'}
          </Link>
        </p>
      )}
    </div>
  );
}
