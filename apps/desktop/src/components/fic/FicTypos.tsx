import { useCallback, useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../../api';
import type { FicDetail, FixItem } from '../../api/types';
import { errorText } from '../../lib/errors';
import { formatNumber, plural } from '../../lib/format';
import { useLibrary } from '../../state/LibraryContext';
import { Scratch } from '../Scratch';
import { btnLinkText, btnSecondary } from '../ui';

interface Props {
  detail: FicDetail;
  busy: boolean;
  onProblem: (problem: string | null) => void;
  onChanged: () => Promise<void>;
}

// The typo fixes of one fic, and its Canadian spelling.
export function FicTypos({ detail, busy, onProblem, onChanged }: Props) {
  const { fics } = useLibrary();
  // The typo fixes of this fic. Read again whenever the counts change.
  const [fixes, setFixes] = useState<FixItem[] | null>(null);
  // Its words in Canadian spelling, as one line.
  const [spelling, setSpelling] = useState<FixItem | null>(null);
  const loadFixes = useCallback(async () => {
    try {
      const all = await api.fixesList(detail.id);
      setFixes(all.filter((f) => f.kind !== 'mine' && f.kind !== 'canadian'));
      setSpelling(all.find((f) => f.kind === 'canadian') ?? null);
    } catch {
      setFixes([]);
    }
  }, [detail.id]);
  useEffect(() => {
    void loadFixes();
  }, [loadFixes, fics, detail.typos_new, detail.typos_unsure]);

  const answerFix = async (f: FixItem, apply: boolean) => {
    onProblem(null);
    try {
      await api.fixesAnswer([{ fic_id: f.fic_id, key: f.key }], apply);
    } catch (e) {
      onProblem(errorText(e, 'That change could not be saved. Try again.'));
    }
    await Promise.all([loadFixes(), onChanged()]);
  };

  return (
    <>
      {spelling && (
        <p className="text-base text-muted">
          {spelling.state === 'undone' ? 'Kept in the American spelling.' : `${plural(spelling.places, 'word', 'words')} to Canadian spelling.`}{' '}
          <button type="button" disabled={busy} className={btnLinkText} onClick={() => void answerFix(spelling, spelling.state === 'undone')}>
            {spelling.state === 'undone' ? 'Use Canadian' : 'Undo'}
          </button>
        </p>
      )}

      {fixes && fixes.length > 0 && (
        <section aria-labelledby="fic-typos" className="flex flex-col gap-1">
          <h3 id="fic-typos" className="text-sm font-medium uppercase tracking-wider text-muted">
            Typos
          </h3>
          {detail.typos_new + detail.typos_unsure > 0 ? (
            <p className="text-base text-text">
              {formatNumber(detail.typos_new)} fixed, {formatNumber(detail.typos_unsure)} to look at.{' '}
              <Link to={`/review?tab=typos&fic=${detail.id}`} state={{ fromFic: true }} className={btnLinkText}>
                Look at them
              </Link>
            </p>
          ) : (
            // All answered: the list is here, with the ones put back, so each can still be changed.
            <ul className="flex flex-col gap-2">
              {fixes.map((f) => (
                <li key={f.key} className="flex flex-wrap items-center justify-between gap-3 text-base">
                  <span>
                    <Scratch old={f.old} next={f.new} />{' '}
                    <span className="text-sm text-muted">{f.state === 'undone' ? 'Left as it was' : 'Fixed'}</span>
                  </span>
                  <button
                    type="button"
                    className={btnSecondary}
                    disabled={busy}
                    onClick={() => void answerFix(f, f.state === 'undone')}
                  >
                    {f.state === 'undone' ? 'Fix it' : 'Undo'}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
    </>
  );
}
