import { Elsewhere } from './Elsewhere';
import { knownTitle, otherSite, sitesToTry } from '../lib/elsewhere';
import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { api, fetchPace } from '../api';
import type { ImportOutcome, Wanted } from '../api/types';
import { errorText } from '../lib/errors';
import { formatNumber, plural } from '../lib/format';
import { isAndroid } from '../lib/platform';
import { gettingCount, isFinished, rowTitle, statusText, type FetchRow } from '../lib/fetchRows';
import { useFetch } from '../state/FetchContext';
import { useImport } from '../state/ImportContext';
import { Dialog } from './Dialog';
import { Fold } from './Fold';
import { Notice } from './Notice';
import { areaCls, btnPrimary, btnSecondary, btnLinkText } from './ui';

// Results of files are grouped by kind. Each group shows only if it has something in it.
function Results({ results }: { results: ImportOutcome[] }) {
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

// Why a pasted link was not taken. A link to another site gets its own words, so that it does not look like a typing slip.
function linkProblem(url: string, e: unknown): string {
  const plain = errorText(e, 'That is not an AO3 or FF.net fic link.');
  try {
    const host = new URL(url).hostname.replace(/^(www|m)\./, '');
    if (host && !/(^|\.)(archiveofourown\.(org|com|net)|ao3\.org|fanfiction\.net)$/.test(host)) {
      return `The app only gets fics from AO3 and FF.net, not from ${host}. Use the PDF instead.`;
    }
  } catch {
    // Not an address at all: the plain line fits.
  }
  return plain;
}

// A PDF with no address inside it. The person can keep the PDF as the fic, or paste the story's link.
function NoLinkPdf({ item }: { item: Wanted }) {
  const { refreshWanted, usePdfs, pdfUse, forget } = useFetch();
  const [open, setOpen] = useState(false);
  const [url, setUrl] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const waiting = pdfUse.left.includes(item.key);
  const working = pdfUse.left[0] === item.key;
  const problem = error ?? pdfUse.problems[item.key] ?? null;

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.wantedLink(item.key, url.trim());
      refreshWanted();
    } catch (e) {
      setError(linkProblem(url.trim(), e));
    } finally {
      setBusy(false);
    }
  };

  const useIt = () => {
    setError(null);
    setOpen(false);
    usePdfs([item.key]);
  };

  return (
    <li className="rounded-lg border border-line p-4" data-testid={item.key}>
      <p className="break-words font-medium">{item.title}</p>
      {problem && !waiting && <Notice className="mt-3">{problem}</Notice>}
      {waiting && <p className="mt-1 text-sm text-muted lg:text-base">{working ? 'Making the fic from your PDF' : 'Waiting its turn'}</p>}
      {!waiting && open && (
        <div className="mt-3 flex flex-col gap-2">
          <label htmlFor={`link-${item.key}`} className="text-sm text-muted lg:text-base">
            Link to the story on AO3 or FF.net
          </label>
          <input
            id={`link-${item.key}`}
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            spellCheck={false}
            autoCapitalize="off"
            className={areaCls}
          />
          <div className="flex flex-wrap gap-2">
            <button type="button" disabled={busy || url.trim() === ''} onClick={save} className={btnPrimary}>
              Save link
            </button>
            <button type="button" disabled={busy} onClick={useIt} className={btnSecondary}>
              Use the PDF
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setOpen(false);
                setError(null);
              }}
              className={btnSecondary}
            >
              Cancel
            </button>
          </div>
        </div>
      )}
      {!waiting && !open && (
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <button type="button" onClick={useIt} className={btnSecondary}>
            Use the PDF
          </button>
          <button type="button" onClick={() => setOpen(true)} className={btnSecondary}>
            Paste its link
          </button>
          <button type="button" onClick={() => forget(item.key)} className={`${btnLinkText} px-2`}>
            Remove
          </button>
        </div>
      )}
    </li>
  );
}

// The PDFs with no link. They stay here until the person has decided about each one, also after the results of the
// files are closed and after a restart.
function NoLinkPdfs({ list }: { list: Wanted[] }) {
  const { usePdfs, pdfUse } = useFetch();
  const [shown, setShown] = useState(WANTED_PAGE);
  const free = list.filter((w) => !pdfUse.left.includes(w.key));
  if (list.length === 0 && pdfUse.made === 0) return null;
  return (
    <section className="flex flex-col gap-3" aria-labelledby="pdfs-no-link">
      {list.length > 0 && (
        <>
          <h3 id="pdfs-no-link" className="text-base font-medium">
            {plural(list.length, 'PDF has', 'PDFs have')} no link
          </h3>
          <p className="text-sm text-muted lg:text-base">
            {list.length === 1 ? 'Use it' : 'Use them'} as {list.length === 1 ? 'it is' : 'they are'}, with the notes taken out. A link gets a fresh copy instead, and later new chapters.
          </p>
        </>
      )}
      {pdfUse.left.length > 0 && (
        <p className="text-base" aria-live="polite">
          Making fics from your PDFs, {formatNumber(pdfUse.left.length)} to go
        </p>
      )}
      {pdfUse.made > 0 && pdfUse.left.length === 0 && (
        <p className="text-sm text-mossLight lg:text-base" aria-live="polite">
          {plural(pdfUse.made, 'fic', 'fics')} added from your PDFs.
        </p>
      )}
      {free.length > 1 && (
        <div>
          <button type="button" onClick={() => usePdfs(free.map((w) => w.key))} className={btnSecondary}>
            Use all {formatNumber(free.length)} PDFs
          </button>
        </div>
      )}
      <ul className="flex flex-col gap-3">
        {list.slice(0, shown).map((w) => (
          <NoLinkPdf key={w.key} item={w} />
        ))}
      </ul>
      {list.length > shown && (
        <button type="button" onClick={() => setShown((n) => n + WANTED_PAGE)} className={`${btnLinkText} self-start`}>
          Show {formatNumber(Math.min(WANTED_PAGE, list.length - shown))} more
        </button>
      )}
    </section>
  );
}

const ACTIVE = new Set<FetchRow['state']['status']>(['working', 'adding', 'needs_you']);

// The wanted list: what is being got now, the fics waiting (with Remove), the failed ones, and PDFs that stood in.
const WANTED_PAGE = 50;
function WantedSection() {
  const { rows, summary, forget, retryWanted, pdfsUsed, getElsewhere } = useFetch();
  const [list, setList] = useState<Wanted[]>([]);
  const [shown, setShown] = useState(WANTED_PAGE);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let off: (() => void) | null = null;
    let disposed = false;
    const load = () => void api.wantedList().then(setList).catch(() => {});
    load();
    void api.onWantedChanged(load).then((u) => (disposed ? u() : (off = u)));
    return () => {
      disposed = true;
      off?.();
    };
  }, []);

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
function LinksSection() {
  const { addLinks, rows, summary, clearFinished, cancelAll } = useFetch();
  const [text, setText] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);
  const canPaste = typeof navigator !== 'undefined' && typeof navigator.clipboard?.readText === 'function';
  const lines = text.split('\n').length;

  const submit = async () => {
    setError(null);
    setInfo(null);
    setBusy(true);
    try {
      const r = await addLinks(text);
      setText('');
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

  const finished = summary.finished;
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
          AO3 or FF.net, one or many.
        </p>
      </div>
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
      {info && (
        <p className="text-sm text-muted lg:text-base" aria-live="polite">
          {info}
        </p>
      )}
    </section>
  );
}

// The person's own lists on the two sites. Each opens on its own page, as it can be long.
function AccountsSection() {
  const { closeSheet } = useImport();
  return (
    <section className="flex flex-col gap-3" aria-labelledby="from-accounts">
      <h3 id="from-accounts" className="text-base font-medium">
        From your accounts
      </h3>
      <div className="flex flex-col gap-3 sm:flex-row">
        <Link to="/mine/ao3" onClick={closeSheet} className={btnSecondary}>
          AO3 bookmarks
        </Link>
        <Link to="/mine/ffnet" onClick={closeSheet} className={btnSecondary}>
          FF.net favourites
        </Link>
      </div>
    </section>
  );
}

// Add fics: paste links, or choose files and watch their progress. Closing it does not stop an import or a fetch.
export function AddFicsSheet() {
  const { sheetOpen, closeSheet, running, progress, results, error, start, cancel, dismissResults, copying, queued, quiet } = useImport();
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
  const showingProgress = running && progress && !quiet;
  // File progress and results take the sheet for themselves, unless fics are being fetched as well.
  const filesAtWork = showingProgress || finishedAll || (!running && copying !== null);
  const { rows } = useFetch();

  return (
    <Dialog open={sheetOpen} onClose={closeSheet} title="Add fics" full testId="add-fics">
      <div className="flex flex-col gap-8">
        {(!filesAtWork || rows.length > 0) && <LinksSection />}
        <WantedSection />
        {!filesAtWork && !isAndroid() && <AccountsSection />}

        <div className={filesAtWork ? 'order-first flex flex-col gap-6' : 'flex flex-col gap-6 border-t border-line pt-6'}>
          {!filesAtWork && <h3 className="text-base font-medium">Or add files you have</h3>}
          {pickError && <Notice>{pickError}</Notice>}
          {error && <Notice>{error}</Notice>}

          {!running && !results && copying !== null && (
            <p className="text-base" aria-live="polite">
              Copying files, {formatNumber(copying)} so far
            </p>
          )}

          {!running && !results && copying === null && (
            <div className="flex flex-col gap-6">
              <p className="text-base text-muted lg:text-base">
                {isAndroid()
                  ? 'You can also share an EPUB to this app. For the Download folder, choose files: Android keeps the folder itself closed to apps.'
                  : 'Files or folders can also be dropped anywhere in this window, a Calibre library folder included.'}
              </p>
              <div className="flex flex-wrap gap-3">
                <button type="button" disabled={picking} onClick={() => choose('files')} className={btnSecondary}>
                  Choose files
                </button>
                <button type="button" disabled={picking} onClick={() => choose('folder')} className={btnSecondary}>
                  Choose a folder
                </button>
              </div>
            </div>
          )}

          {showingProgress && (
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
        </div>
      </div>
    </Dialog>
  );
}
