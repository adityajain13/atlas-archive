import { Elsewhere } from '../Elsewhere';
import { knownTitle, sitesToTry } from '../../lib/elsewhere';
import { useEffect, useState } from 'react';
import { api } from '../../api';
import type { Wanted } from '../../api/types';
import { useSubscription } from '../../lib/useSubscription';
import { formatNumber } from '../../lib/format';
import { gettingCount, type FetchRow } from '../../lib/fetchRows';
import { useFetch } from '../../state/FetchContext';
import { Fold } from '../Fold';
import { Notice } from '../Notice';
import { btnSecondary, btnLinkText } from '../ui';
import { NoLinkPdfs } from './NoLinkPdfs';

const ACTIVE = new Set<FetchRow['state']['status']>(['working', 'adding', 'needs_you']);

// The wanted list: what is being got now, the fics waiting (with Remove), the failed ones, and PDFs that stood in.
export const WANTED_PAGE = 50;

export function WantedSection() {
  const { rows, forget, retryWanted, pdfsUsed, getElsewhere } = useFetch();
  const [list, setList] = useState<Wanted[]>([]);
  const [shown, setShown] = useState(WANTED_PAGE);
  const [error, setError] = useState<string | null>(null);

  const load = () => void api.wantedList().then(setList).catch(() => {});
  useEffect(load, []);
  useSubscription(api.onWantedChanged, load);

  const waiting = list.filter((w) => w.state === 'waiting');
  const failed = list.filter((w) => w.state === 'failed');
  const noLink = list.filter((w) => w.state === 'no_link');
  // Gone from their site since before the app was last closed. One from now has its own row.
  const lost = list.filter((w) => w.state === 'gone' && !rows.some((r) => r.key === w.key));
  // Y is everything this session has finished, plus what is running now, plus what the list still holds waiting.
  // A waiting entry whose row is already running is counted once, as running.
  const { done: place, total } = gettingCount(rows, waiting);
  const working = rows.some((r) => ACTIVE.has(r.state.status));

  return (
    <div className="flex flex-col gap-4 border-b border-line pb-6" aria-label="Fics to get">
      {working && (
        <p className="text-base font-medium" aria-live="polite">
          Getting {formatNumber(place)} of {formatNumber(total)}
        </p>
      )}
      <NoLinkPdfs list={noLink} />
      {waiting.length > 0 && (
        <Fold label="Waiting" count={waiting.length}>
          <ul className="mt-2 divide-y divide-line">
            {waiting.slice(0, shown).map((w) => (
              <li key={w.key} className="flex items-center justify-between gap-3 py-2 text-sm lg:text-base">
                <span className="min-w-0 truncate">{w.title}</span>
                <button
                  type="button"
                  onClick={() => {
                    forget(w.key);
                    setList((l) => l.filter((x) => x.key !== w.key));
                  }}
                  className={btnLinkText}
                >
                  Remove
                </button>
              </li>
            ))}
          </ul>
          {waiting.length > shown && (
            <button type="button" onClick={() => setShown((n) => n + WANTED_PAGE)} className={`${btnLinkText} mt-2`}>
              Show {formatNumber(Math.min(WANTED_PAGE, waiting.length - shown))} more
            </button>
          )}
        </Fold>
      )}
      {failed.length > 0 && (
        <div className="flex flex-col gap-2">
          <p className="text-sm text-muted lg:text-base">
            {formatNumber(failed.length)} failed.
          </p>
          <ul className="divide-y divide-line">
            {failed.slice(0, 20).map((w) => (
              <li key={w.key} className="py-2 text-sm lg:text-base">
                <span className="font-medium">{w.title}</span>
                {w.reason && <span className="block text-muted">{w.reason}</span>}
              </li>
            ))}
          </ul>
          <div>
            <button
              type="button"
              onClick={() => {
                setError(null);
                retryWanted();
                void api.wantedList().then(setList).catch(() => setError('The list could not be read. Try again.'));
              }}
              className={btnSecondary}
            >
              Try these again
            </button>
          </div>
        </div>
      )}
      {lost.length > 0 && (
        <div className="flex flex-col gap-3">
          <p className="text-sm text-muted lg:text-base">{lost.length === 1 ? '1 fic is' : `${formatNumber(lost.length)} fics are`} gone from the site.</p>
          <ul className="flex flex-col gap-3">
            {lost.slice(0, 20).map((w) => (
              <li key={w.key} className="flex flex-col items-start gap-3 rounded-lg border border-line p-4">
                <span className="break-words font-medium">{knownTitle(w.title, w.url) ?? w.title}</span>
                <Elsewhere title={knownTitle(w.title, w.url)} sites={sitesToTry(w.site ?? '')} onFound={(url) => getElsewhere(url, { goneKey: w.key })} />
                <button type="button" onClick={() => forget(w.key)} className={btnLinkText}>
                  Remove
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {pdfsUsed > 0 && (
        <p className="text-sm text-muted lg:text-base">
          {pdfsUsed === 1 ? '1 is gone from the site. Your PDF was used instead.' : `${formatNumber(pdfsUsed)} are gone from the site. Your PDFs were used instead.`}
        </p>
      )}
      {error && <Notice>{error}</Notice>}
    </div>
  );
}
