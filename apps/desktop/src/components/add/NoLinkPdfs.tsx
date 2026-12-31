import { useState } from 'react';
import { api } from '../../api';
import type { Wanted } from '../../api/types';
import { errorText } from '../../lib/errors';
import { formatNumber, plural } from '../../lib/format';
import { useFetch } from '../../state/FetchContext';
import { Notice } from '../Notice';
import { areaCls, btnPrimary, btnSecondary, btnLinkText } from '../ui';
import { WANTED_PAGE } from './Wanted';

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
export function NoLinkPdfs({ list }: { list: Wanted[] }) {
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
