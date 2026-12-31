import { Elsewhere } from '../Elsewhere';
import { knownTitle, otherSite } from '../../lib/elsewhere';
import { useEffect, useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { api, fetchPace } from '../../api';
import { errorText } from '../../lib/errors';
import { formatNumber, plural } from '../../lib/format';
import { isAndroid } from '../../lib/platform';
import { isFinished, rowTitle, statusText, type FetchRow } from '../../lib/fetchRows';
import { useFetch } from '../../state/FetchContext';
import { useImport } from '../../state/ImportContext';
import { Notice } from '../Notice';
import { areaCls, btnPrimary, btnSecondary, btnLinkText } from '../ui';

// One fic from a pasted link: its title or address, what it is doing in words, and the actions that fit that state.
function FetchRowItem({ row }: { row: FetchRow }) {
  const { cancel, retry, checkForNewer, decideNewer, showSite, doCheck, usePdfNow, getElsewhere } = useFetch();
  const { closeSheet } = useImport();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const s = row.state;
  const pace = fetchPace();
  const decide = async (which: 'new' | 'mine') => {
    setBusy(true);
    setError(null);
    try {
      await decideNewer(row.key, which);
    } catch (e) {
      setError(errorText(e, 'That choice could not be saved. Try again.'));
    } finally {
      setBusy(false);
    }
  };
  const buttons = 'mt-3 flex flex-wrap gap-2';
  // The site did not give the fic, but the person added a PDF of it.
  const stuck = s.status === 'needs_you' || s.status === 'failed' || s.status === 'cancelled' || (s.status === 'waiting' && s.why !== undefined);
  const [hasPdf, setHasPdf] = useState(false);
  const [title, setTitle] = useState<string | null>(null);
  useEffect(() => {
    if (!stuck) return;
    let live = true;
    api
      .wantedList()
      .then((list) => {
        if (!live) return;
        const entry = list.find((w) => w.key === row.key);
        setHasPdf(entry?.has_pdf ?? false);
        setTitle((t) => t ?? knownTitle(entry?.title ?? null, entry?.url ?? row.url));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [stuck, row.key, row.url]);
  const pdfButton = stuck && hasPdf && (
    <button type="button" onClick={() => void usePdfNow(row.key)} className={btnSecondary}>
      Use my PDF
    </button>
  );

  return (
    <li className="rounded-lg border border-line p-4" data-testid={`fetch-row-${row.key}`}>
      <p className="break-words font-medium">{rowTitle(row)}</p>
      <p className={`mt-1 text-sm lg:text-base ${s.status === 'needs_you' ? 'text-mossLight' : 'text-muted'}`}>{statusText(row, pace)}</p>
      {s.status === 'working' && s.total !== null && (
        <div className="mt-2 h-1 w-full overflow-hidden rounded-full bg-field" aria-hidden="true">
          <div className="h-full bg-moss" style={{ width: `${Math.round((s.done / s.total) * 100)}%` }} />
        </div>
      )}
      {error && <Notice className="mt-3">{error}</Notice>}
      {(s.status === 'waiting' || s.status === 'working') && (
        <div className={buttons}>
          {s.status === 'waiting' && s.check && (
            <button type="button" onClick={() => doCheck(row.key)} className={btnSecondary}>
              Do the check
            </button>
          )}
          {pdfButton}
          <button type="button" onClick={() => cancel(row.key)} className={btnSecondary}>
            Cancel
          </button>
        </div>
      )}
      {s.status === 'needs_you' && (
        <div className={buttons}>
          <button type="button" onClick={showSite} className={btnSecondary}>
            Open the page
          </button>
          {pdfButton}
          <button type="button" onClick={() => cancel(row.key)} className={btnSecondary}>
            Cancel
          </button>
        </div>
      )}
      {(s.status === 'failed' || s.status === 'cancelled') && (
        <div className={buttons}>
          <button type="button" onClick={() => retry(row.key)} className={btnSecondary}>
            Try again
          </button>
          {pdfButton}
        </div>
      )}
      {s.status === 'failed' && s.gone && (
        <div className="mt-3">
          {s.pdfFic !== undefined && <p className="mb-3 text-sm text-muted lg:text-base">Your PDF was used instead.</p>}
          <Elsewhere title={title} sites={[otherSite(row.site)]} onFound={(url) => getElsewhere(url, { ficId: s.pdfFic, goneKey: row.key })} />
        </div>
      )}
      {s.status === 'already' && (
        <div className={buttons}>
          <button type="button" onClick={() => checkForNewer(row.key)} className={btnSecondary}>
            Check for a newer copy
          </button>
        </div>
      )}
      {s.status === 'newer' && row.decided === null && (
        <div className={buttons}>
          <button type="button" disabled={busy} onClick={() => decide('new')} className={btnSecondary}>
            Use the new copy
          </button>
          <button type="button" disabled={busy} onClick={() => decide('mine')} className={btnSecondary}>
            Keep mine
          </button>
        </div>
      )}
      {s.status === 'added' && s.review > 0 && (
        <div className={buttons}>
          <Link to="/review" onClick={closeSheet} className={btnLinkText}>
            Review {formatNumber(s.review)} {s.review === 1 ? 'part' : 'parts'}
          </Link>
        </div>
      )}
    </li>
  );
}

// The paste box and the list of fics it started. Links come first: the person asked for this to be the main way.
export function LinksSection() {
  const { addLinks, rows, summary, clearFinished, cancelAll } = useFetch();
  const { closeSheet, asRead, setAsRead } = useImport();
  const navigate = useNavigate();
  const [series, setSeries] = useState<string[]>([]);
  const [text, setText] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);
  const canPaste = typeof navigator !== 'undefined' && typeof navigator.clipboard?.readText === 'function';
  const lines = text.split('\n').length;

  const submit = async () => {
    setError(null);
    setInfo(null);
    setSeries([]);
    setBusy(true);
    try {
      const r = await addLinks(text, asRead);
      setText('');
      // Only a series: straight to the page where its parts are chosen.
      if (r.series.length === 1 && r.added + r.duplicates === 0) {
        closeSheet();
        navigate(`/mine/series-${r.series[0]}`);
        return;
      }
      setSeries(r.series);
      const notes: string[] = [];
      if (r.skipped > 0) notes.push(`Skipped ${plural(r.skipped, 'line', 'lines')} with no fic link.`);
      if (r.duplicates > 0) notes.push(`${plural(r.duplicates, 'link')} already in the list.`);
      setInfo(notes.join(' ') || null);
    } catch (e) {
      setError(errorText(e, 'The links could not be read. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  const paste = async () => {
    setError(null);
    try {
      const pasted = await navigator.clipboard.readText();
      setText((t) => (t.trim() ? `${t.trimEnd()}\n${pasted}` : pasted));
    } catch {
      setError('The clipboard could not be read. Paste into the box instead.');
    }
  };

  const total = rows.length;

  return (
    <section className="flex flex-col gap-4">
      {/* What is being fetched comes first, so it is on screen without scrolling. */}
      {total > 0 && (
        <div className="flex flex-col gap-3 border-b border-line pb-6">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="text-base font-medium" aria-live="polite">
              {summary.running > 0 ? `Working on ${formatNumber(total)} ${total === 1 ? 'fic' : 'fics'}` : `${formatNumber(total)} ${total === 1 ? 'fic' : 'fics'} from links`}
            </p>
            <div className="flex gap-2">
              {summary.running > 0 && (
                <button type="button" onClick={cancelAll} className={btnLinkText}>
                  Cancel all
                </button>
              )}
              {rows.some(isFinished) && (
                <button type="button" onClick={clearFinished} className={btnLinkText}>
                  Clear finished
                </button>
              )}
            </div>
          </div>
          {summary.running > 0 && (
            <p className="text-sm text-muted lg:text-base">Chapters load at reading pace, as the site asks. {isAndroid() ? 'You can leave the app: a notification shows how it is going.' : 'You can minimise the window, but keep the app open.'}</p>
          )}
          <ul className="flex flex-col gap-3">
            {rows.map((row) => (
              <FetchRowItem key={row.key} row={row} />
            ))}
          </ul>
        </div>
      )}
      <div className="flex flex-col gap-2">
        <label htmlFor="links-input" className="text-base font-medium">
          {total > 0 ? 'Add more links' : 'Paste links'}
        </label>
        <textarea
          id="links-input"
          rows={Math.min(8, Math.max(3, lines))}
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="https://archiveofourown.org/works/..."
          aria-describedby="links-help"
          spellCheck={false}
          autoCapitalize="off"
          className={areaCls}
        />
        <p id="links-help" className="text-sm text-muted lg:text-base">
          AO3 or FF.net, one or many. An AO3 series link works too.
        </p>
      </div>
      <label className="-my-2 flex min-h-11 w-fit cursor-pointer items-center gap-3 text-base">
        <input type="checkbox" checked={asRead} onChange={(e) => setAsRead(e.target.checked)} className="atlas-check" />
        I have read these already
      </label>
      <div className="flex gap-3">
        <button type="button" disabled={busy || text.trim() === ''} onClick={submit} className={`${btnPrimary} flex-1 sm:flex-none`}>
          Get fics
        </button>
        {canPaste && (
          <button type="button" onClick={paste} className={`${btnSecondary} flex-1 sm:flex-none`}>
            Paste
          </button>
        )}
      </div>
      {error && <Notice>{error}</Notice>}
      {series.length > 0 && (
        <div className="flex flex-col items-start text-sm text-muted lg:text-base">
          {series.map((n, i) => (
            <Link key={n} to={`/mine/series-${n}`} onClick={closeSheet} className={btnLinkText}>
              {series.length === 1 ? 'Choose from the series' : `Choose from series ${i + 1} of ${series.length}`}
            </Link>
          ))}
        </div>
      )}
      {info && (
        <p className="text-sm text-muted lg:text-base" aria-live="polite">
          {info}
        </p>
      )}
    </section>
  );
}
