import { SITES, siteOfLink } from '../lib/filters';
import { Fragment, useCallback, useEffect, useMemo, useState, type ReactNode } from 'react';
import { Link, useLocation, useNavigate, useParams } from 'react-router-dom';
import { api } from '../api';
import type { Decision, FicDetail, FixItem, PassageItem, ReadingStatus } from '../api/types';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { Cover } from '../components/Cover';
import { Dialog } from '../components/Dialog';
import { Loading } from '../components/Loading';
import { Notice } from '../components/Notice';
import { Scratch } from '../components/Scratch';
import { Picker } from '../components/Picker';
import { PillInput, withTyped } from '../components/PillInput';
import { joinPairings, splitPairings, tidyPairing } from '../lib/pairings';
import { btnDangerText, btnGuess, btnLinkText, btnPrimary, btnSecondary, chipCls, fieldCls } from '../components/ui';
import { errorText } from '../lib/errors';
import { exportFileName } from '../lib/fileName';
import { formatNumber, plural, sentences } from '../lib/format';
import { checkWords as checkWordsFor } from '../lib/checks';
import { FIC_STATUS_LABEL, POSITION_LABEL, READING_LABEL, SITE_LABEL } from '../lib/labels';
import { useFetch } from '../state/FetchContext';
import { useImport } from '../state/ImportContext';
import { Elsewhere } from '../components/Elsewhere';
import { sitesToTry } from '../lib/elsewhere';
import { useLibrary } from '../state/LibraryContext';

// Long chapter lists start at this many rows, on every size.
const CHAPTERS_FIRST = 12;

// One fic: its cover and facts, its reading status, and the actions on it.
export function FicPage() {
  const { id: idParam } = useParams();
  const id = Number(idParam);
  const navigate = useNavigate();
  const location = useLocation();
  const { fics } = useLibrary();
  const { getSummary, checkNow, getElsewhere } = useFetch();
  const { openSheet } = useImport();
  const [detail, setDetail] = useState<FicDetail | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [cutsOpen, setCutsOpen] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summaryBusy, setSummaryBusy] = useState(false);
  const [checkBusy, setCheckBusy] = useState(false);
  const [checkWords, setCheckWords] = useState<string | null>(null);
  const [allChapters, setAllChapters] = useState(false);
  // The typo fixes of this fic (spec-typos.md). Read again whenever the counts change.
  const [fixes, setFixes] = useState<FixItem[] | null>(null);
  // Its words in Canadian spelling, as one line.
  const [spelling, setSpelling] = useState<FixItem | null>(null);
  // Where the reader last was, in words the button can show. Only asked for a fic that has been opened.
  const [resume, setResume] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setDetail(await api.getFic(id));
      setLoadError(null);
    } catch (e) {
      setLoadError(errorText(e, 'This fic could not be opened.'));
    }
  }, [id]);

  // Reloads when the library changes, so counts and status stay true after an answer elsewhere.
  useEffect(() => {
    void load();
  }, [load, fics]);

  const loadFixes = useCallback(async () => {
    try {
      const all = await api.fixesList(id);
      setFixes(all.filter((f) => f.kind !== 'mine' && f.kind !== 'canadian'));
      setSpelling(all.find((f) => f.kind === 'canadian') ?? null);
    } catch {
      setFixes([]);
    }
  }, [id]);
  useEffect(() => {
    void loadFixes();
  }, [loadFixes, fics, detail?.typos_new, detail?.typos_unsure]);

  const answerFix = async (f: FixItem, apply: boolean) => {
    setActionError(null);
    try {
      await api.fixesAnswer([{ fic_id: f.fic_id, key: f.key }], apply);
    } catch (e) {
      setActionError(errorText(e, 'That change could not be saved. Try again.'));
    }
    await Promise.all([loadFixes(), load()]);
  };

  const progress = detail?.progress ?? null;
  const toReview = detail && !detail.removed ? detail.review_count + detail.typos_unsure : 0;
  const chapterTotal = detail?.chapters ?? 0;
  const removedNow = detail?.removed ?? false;
  useEffect(() => {
    if (progress === null || removedNow) {
      setResume(null);
      return;
    }
    let live = true;
    api
      .readerOpen(id)
      .then((book) => {
        if (live && book.spot) setResume(`Chapter ${book.spot.chapter + 1} of ${chapterTotal}, ${Math.round(progress * 100)}%`);
      })
      .catch(() => {
        if (live) setResume(null);
      });
    return () => {
      live = false;
    };
  }, [id, progress, chapterTotal, removedNow]);

  const back = () => {
    if (location.key !== 'default') navigate(-1);
    else navigate('/library');
  };

  const run = async (label: string, action: () => Promise<void>) => {
    setBusy(true);
    setActionError(null);
    try {
      await action();
      setNotice(label);
      await load();
    } catch (e) {
      setActionError(errorText(e, 'That did not work. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  // Takes some seconds: it opens the story and maybe its author's page, at the site's pace. The page stays usable.
  const findSummary = async (storyUrl: string) => {
    setSummaryBusy(true);
    setActionError(null);
    try {
      if (await getSummary(id, storyUrl)) await load();
      else setActionError('FF.net has no summary for this fic.');
    } catch (e) {
      setActionError(errorText(e, 'The summary could not be fetched. Try again.'));
    } finally {
      setSummaryBusy(false);
    }
  };

  // Checks now, ignoring the times. The words say what the check found; new chapters reload the page.
  const checkFic = async () => {
    const sourceName = detail ? SITE_LABEL[detail.site] : 'the site';
    setCheckBusy(true);
    setCheckWords(null);
    setActionError(null);
    try {
      const r = await checkNow(id);
      if ('failed' in r) setCheckWords(checkWordsFor('failed', 0, r.failed, sourceName));
      else if ('cancelled' in r) setCheckWords('The check was stopped. Try again.');
      else if ('paused' in r) setCheckWords('The check is paused while other fics are added. It will finish after them.');
      else {
        setCheckWords(checkWordsFor(r.result, r.added));
        if (r.result === 'added' || r.result === 'filled' || r.result === 'asks') await load();
      }
    } catch (e) {
      setActionError(errorText(e, 'The check could not be started. Try again.'));
    } finally {
      setCheckBusy(false);
    }
  };

  const setReading = (status: ReadingStatus) => run(`Marked ${READING_LABEL[status].toLowerCase()}.`, () => api.setReadingStatus([id], status));

  const save = async () => {
    if (!detail) return;
    setBusy(true);
    setActionError(null);
    try {
      const saved = await api.saveCopy(id, exportFileName(detail.title, detail.author));
      if (saved) setNotice('Saved a copy.');
    } catch (e) {
      setActionError(errorText(e, 'The copy could not be saved. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  const open = () => run('', () => api.openFic(id));
  const share = () => run('', () => api.shareFic(id));
  const viewOnline = () => run('', () => api.openSource(id));

  const remove = async () => {
    setRemoving(false);
    await run('Removed. You can put it back from All fics.', () => api.removeFic(id));
  };

  const deleteForGood = async () => {
    setBusy(true);
    try {
      await api.deleteFic(id);
      navigate('/all', { replace: true });
    } catch (e) {
      setDeleting(false);
      setActionError(errorText(e, 'This fic could not be deleted. Try again.'));
    } finally {
      setBusy(false);
    }
  };
  const putBack = () => run('Put back in the library.', () => api.putBackFic(id));

  if (loadError && !detail) {
    return (
      <div className="flex flex-col gap-4 pt-6">
        <Notice>{loadError}</Notice>
        <div className="flex gap-2">
          <button type="button" onClick={() => void load()} className={btnSecondary}>
            Try again
          </button>
          <Link to="/library" className={btnSecondary}>
            Back to the library
          </Link>
        </div>
      </div>
    );
  }
  if (!detail) return <Loading label="Loading the fic" />;

  const shownChapters = allChapters ? detail.chapter_list : detail.chapter_list.slice(0, CHAPTERS_FIRST);
  const sourceLabel = SITE_LABEL[detail.site];

  return (
    <article className="flex flex-col gap-10">
      <button type="button" onClick={back} className={`${btnLinkText} w-fit`}>
        Back
      </button>

      <div className="grid gap-8 lg:grid-cols-[240px_minmax(0,1fr)] lg:gap-12">
        <div data-hero-cover className="mx-auto w-full max-w-[240px] rounded-lg lg:mx-0">
          <Cover fic={detail} eager />
        </div>

        <div className="flex min-w-0 flex-col gap-6">
          <header>
            <h1 className="text-4xl font-semibold tracking-tight [overflow-wrap:anywhere] lg:text-5xl">{detail.title}</h1>
            <p className="mt-2 text-base text-muted lg:text-lg">{detail.author}</p>
          </header>

          <p className="max-w-prose text-base text-text">
            {detail.summary ?? <span className="text-muted">No summary saved.</span>}
          </p>
          {!detail.summary && detail.site === 'ffnet' && detail.source_url && !detail.removed && (
            <button type="button" disabled={summaryBusy} onClick={() => void findSummary(detail.source_url!)} className={`${btnLinkText} -mt-3 w-fit`}>
              {summaryBusy ? 'Looking on FF.net' : 'Get it from FF.net'}
            </button>
          )}

          {!detail.removed && (detail.gone || detail.from_pdf) && (
            <div className="-mt-3 flex flex-col items-start gap-3">
              <p className="text-sm text-muted lg:text-base">
                {detail.from_pdf
                  ? detail.site === 'other'
                    ? 'Made from your PDF.'
                    : `Made from your PDF, because it is not on ${sourceLabel} any more.`
                  : `This fic is not on ${sourceLabel} any more. Your copy is safe.`}
              </p>
              <Elsewhere
                title={detail.title}
                sites={sitesToTry(detail.site)}
                onFound={async (url) => {
                  await getElsewhere(url, { ficId: id });
                  openSheet();
                }}
              />
            </div>
          )}
          {!detail.removed && (detail.site === 'ao3' || detail.site === 'ffnet') && detail.source_url && (
            <div className="-mt-3 flex flex-col items-start gap-2">
              <button type="button" disabled={checkBusy} onClick={() => void checkFic()} className={`${btnLinkText} w-fit`}>
                {checkBusy ? 'Checking' : 'Check for new chapters'}
              </button>
              {checkWords && (
                <p role="status" className="text-sm text-mossLight lg:text-base">
                  {checkWords}
                </p>
              )}
            </div>
          )}

          {notice && (
            <p role="status" className="text-sm text-mossLight lg:text-base">
              {notice}
            </p>
          )}
          {actionError && <Notice>{actionError}</Notice>}

          {detail.removed ? (
            <div className="flex flex-wrap items-center gap-3">
              <p className="text-base">This fic is removed from the library.</p>
              <button type="button" disabled={busy} onClick={() => void putBack()} className={btnPrimary}>
                Put back
              </button>
              <button type="button" disabled={busy} onClick={() => setDeleting(true)} className={btnDangerText}>
                Delete for good
              </button>
            </div>
          ) : (
            <div className="flex flex-wrap items-start gap-2">
              {progress === null ? (
                <Link to={`/read/${id}`} className={btnPrimary}>
                  Start reading
                </Link>
              ) : (
                <span className="flex flex-col gap-1">
                  <Link to={`/read/${id}`} className={btnPrimary}>
                    Continue
                  </Link>
                  {detail.new_chapters > 0 && (
                    <span className="text-sm text-mossLight">{plural(detail.new_chapters, 'new chapter', 'new chapters')}</span>
                  )}
                  {resume && <span className="text-sm text-muted">{resume}</span>}
                </span>
              )}
              {toReview > 0 && (
                // One way in for the whole fic: the notes first, and the typos when no note is left.
                <Link to={`/review?fic=${id}${detail.review_count > 0 ? '' : '&tab=typos'}`} state={{ fromFic: true }} className={btnGuess}>
                  Review {plural(toReview, 'part', 'parts')}
                </Link>
              )}
              <button type="button" disabled={busy} onClick={() => void open()} className={btnSecondary}>
                Open in another app
              </button>
              <button type="button" disabled={busy} onClick={() => void save()} className={btnSecondary}>
                Save a copy
              </button>
              {api.canShare && (
                <button type="button" disabled={busy} onClick={() => void share()} className={btnSecondary}>
                  Share
                </button>
              )}
              <button type="button" disabled={busy} onClick={() => setEditing(true)} className={btnSecondary}>
                Edit details
              </button>
              {detail.source_url && (
                <button type="button" disabled={busy} onClick={() => void viewOnline()} className={btnSecondary}>
                  View online
                </button>
              )}
              <button type="button" disabled={busy} onClick={() => setRemoving(true)} className={btnDangerText}>
                Remove
              </button>
            </div>
          )}

          <div>
            <p id="reading-label" className="mb-2 text-sm text-muted lg:text-base">
              Reading status
            </p>
            <div role="group" aria-labelledby="reading-label" className="flex flex-wrap gap-2">
              {(['to_read', 'reading', 'read'] as ReadingStatus[]).map((s) => (
                <button
                  key={s}
                  type="button"
                  aria-pressed={detail.reading_status === s}
                  disabled={busy}
                  onClick={() => void setReading(s)}
                  className={chipCls}
                >
                  {READING_LABEL[s]}
                </button>
              ))}
            </div>
          </div>

          <dl className="grid grid-cols-2 gap-x-8 gap-y-5 sm:grid-cols-3">
            <Fact label={splitPairings(detail.pairing).length > 1 ? 'Pairings' : 'Pairing'} value={<FactLinks between=", " none="No pairing" items={splitPairings(detail.pairing).map((x) => ({ text: x, to: allWith({ pairing: x }) }))} />} />
            <Fact label="Story" value={FIC_STATUS_LABEL[detail.fic_status]} />
            <Fact label="Source" value={sourceLabel} />
            <Fact label={detail.fandoms.length > 1 ? 'Fandoms' : 'Fandom'} value={<FactLinks between=" / " none="No fandom" items={detail.fandoms.map((f) => ({ text: f.name, to: allWith({ fandom: String(f.id) }) }))} />} />
            <Fact label="Words" value={formatNumber(detail.words)} />
            <Fact label="Chapters" value={formatNumber(detail.chapters)} />
          </dl>

          <p className="text-base text-text">
            {plural(detail.cut_count, 'note', 'notes')} cut
            {detail.translation_count > 0 && <>, {plural(detail.translation_count, 'translation', 'translations')} kept</>}{' '}
            <button type="button" onClick={() => setCutsOpen(true)} className={btnLinkText}>
              See what was cut
            </button>
          </p>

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
                  <Link to={`/review?tab=typos&fic=${id}`} state={{ fromFic: true }} className={btnLinkText}>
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

          {detail.problems.length > 0 && (
            <ul className="flex flex-col gap-1 text-sm text-muted lg:text-base">
              {detail.problems.map((p) => (
                <li key={p}>{p}</li>
              ))}
            </ul>
          )}
        </div>
      </div>

      <section aria-labelledby="chapters-heading" className="rounded-2xl border border-line bg-surface p-5 lg:p-6">
        <h2 id="chapters-heading" className="text-lg font-semibold tracking-tight lg:text-xl">
          Chapters
        </h2>
        <ol className="mt-4 divide-y divide-line">
          {shownChapters.map((c) => (
            // Phones: the number and title share a line, and the words and marks sit under the title.
            <li key={c.index} className="flex flex-wrap items-baseline gap-x-4 gap-y-1 py-3 text-base">
              <span className="w-8 shrink-0 tabular-nums text-muted">{c.index}</span>
              <span className="min-w-0 flex-1">{c.title}</span>
              <span className="flex basis-full flex-wrap gap-x-4 pl-12 sm:basis-auto sm:pl-0">
                <span className="tabular-nums text-muted">{plural(c.words, 'word', 'words')}</span>
                {c.cuts > 0 && <span className="text-sm text-muted">{plural(c.cuts, 'cut', 'cuts')}</span>}
                {c.reviews > 0 && <span className="text-sm text-mossLight">{plural(c.reviews, 'part to review', 'parts to review')}</span>}
              </span>
            </li>
          ))}
        </ol>
        {detail.chapter_list.length > CHAPTERS_FIRST && (
          <button type="button" onClick={() => setAllChapters((v) => !v)} aria-expanded={allChapters} className={`${btnLinkText} mt-3`}>
            {allChapters ? 'Show fewer chapters' : `Show all ${formatNumber(detail.chapter_list.length)} chapters`}
          </button>
        )}
      </section>

      <EditSheet open={editing} detail={detail} onClose={() => setEditing(false)} onSaved={async (msg) => { setEditing(false); setNotice(msg); await load(); }} />
      <WhatWasCut open={cutsOpen} ficId={id} onClose={() => setCutsOpen(false)} onChanged={load} />
      <ConfirmDialog
        open={removing}
        title="Remove this fic?"
        message="It leaves the library and the shelves. You can put it back from All fics, under Removed."
        confirmLabel="Remove"
        danger
        busy={busy}
        onConfirm={() => void remove()}
        onCancel={() => setRemoving(false)}
      />
      <ConfirmDialog
        open={deleting}
        title="Delete this fic for good?"
        message="Its files, your answers, your edits and your place in it are deleted from this device. This cannot be undone."
        confirmLabel="Delete for good"
        danger
        busy={busy}
        onConfirm={() => void deleteForGood()}
        onCancel={() => setDeleting(false)}
      />
    </article>
  );
}

// All fics, filtered by one thing on this page.
const allWith = (by: Record<string, string>) => `/all?${new URLSearchParams(by).toString()}`;

function FactLinks({ items, between, none }: { items: { text: string; to: string }[]; between: string; none: string }) {
  if (items.length === 0) return <>{none}</>;
  return (
    <>
      {items.map((x, i) => (
        <Fragment key={x.to}>
          {i > 0 && <span className="text-muted">{between}</span>}
          <Link to={x.to} className="rounded py-1 text-mossLight hover:underline">
            {x.text}
          </Link>
        </Fragment>
      ))}
    </>
  );
}

function Fact({ label, value }: { label: string; value: ReactNode }) {
  return (
    <div className="min-w-0">
      <dt className="text-sm text-muted lg:text-base">{label}</dt>
      <dd className="mt-1 [overflow-wrap:anywhere] text-base text-text">{value}</dd>
    </div>
  );
}

// Passages grouped by chapter. A cut can be put back, and a kept one cut again.
function WhatWasCut({ open, ficId, onClose, onChanged }: { open: boolean; ficId: number; onClose: () => void; onChanged: () => Promise<void> }) {
  const [items, setItems] = useState<PassageItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setItems(await api.listCuts(ficId));
      setError(null);
    } catch (e) {
      setError(errorText(e, 'The cut notes could not be read. Try again.'));
    }
  }, [ficId]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const answer = async (item: PassageItem, decision: Decision) => {
    try {
      await api.answer([{ fic_id: item.fic_id, id: item.id }], decision);
      await load();
      await onChanged();
    } catch (e) {
      setError(errorText(e, 'That change could not be saved. Try again.'));
    }
  };

  const groups = new Map<string, PassageItem[]>();
  for (const item of items ?? []) {
    const list = groups.get(item.chapter) ?? [];
    list.push(item);
    groups.set(item.chapter, list);
  }

  return (
    <Dialog open={open} onClose={onClose} title="What was cut" full>
      {error && <Notice className="mb-4">{error}</Notice>}
      {!items && !error && <p className="text-sm text-muted">Loading</p>}
      {items && items.length === 0 && <p className="text-base text-muted">Nothing was cut from this fic.</p>}
      <div className="flex flex-col gap-8">
        {[...groups.entries()].map(([chapter, list]) => (
          <section key={chapter} aria-label={chapter}>
            <h3 className="mb-3 text-sm font-medium uppercase tracking-wider text-muted">{chapter}</h3>
            <ul className="flex flex-col gap-3">
              {list.map((item) => (
                <li key={`${item.fic_id}:${item.id}`} className="rounded-lg border border-line p-4">
                  <p className="text-base">{item.text}</p>
                  <p className="mt-2 text-sm text-faint">
                    {item.kind}, {POSITION_LABEL[item.position]}
                    {item.why.length > 0 ? `. ${sentences(item.why).join(' ')}` : ''}
                  </p>
                  <div className="mt-3">
                    {item.state === 'cut' ? (
                      <button type="button" onClick={() => void answer(item, 'keep')} className={btnSecondary}>
                        Put it back
                      </button>
                    ) : (
                      <button type="button" onClick={() => void answer(item, 'cut')} className={btnSecondary}>
                        Cut again
                      </button>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
    </Dialog>
  );
}

// Edit details: title, author, fandoms as removable chips with suggestions, pairing, fic status and summary.
function EditSheet({
  open,
  detail,
  onClose,
  onSaved,
}: {
  open: boolean;
  detail: FicDetail;
  onClose: () => void;
  onSaved: (message: string) => Promise<void>;
}) {
  const [title, setTitle] = useState(detail.title);
  const [author, setAuthor] = useState(detail.author);
  const [fandoms, setFandoms] = useState<string[]>(detail.fandoms.map((f) => f.name));
  const [fandomInput, setFandomInput] = useState('');
  const [known, setKnown] = useState<string[]>([]);
  const [pairings, setPairings] = useState<string[]>(splitPairings(detail.pairing));
  const [pairingInput, setPairingInput] = useState('');
  const { fics } = useLibrary();
  const knownPairings = useMemo(() => [...new Set((fics ?? []).flatMap((f) => splitPairings(f.pairing)))].sort((a, b) => a.localeCompare(b)), [fics]);
  const [status, setStatus] = useState(detail.fic_status);
  const [site, setSite] = useState(detail.site);
  const [link, setLink] = useState(detail.source_url ?? '');
  const [summary, setSummary] = useState(detail.summary ?? '');
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  // Each time the sheet opens, it starts from what is stored.
  useEffect(() => {
    if (!open) return;
    setTitle(detail.title);
    setAuthor(detail.author);
    setFandoms(detail.fandoms.map((f) => f.name));
    setFandomInput('');
    setPairings(splitPairings(detail.pairing));
    setPairingInput('');
    setStatus(detail.fic_status);
    setSite(detail.site);
    setLink(detail.source_url ?? '');
    setSummary(detail.summary ?? '');
    setError(null);
    api
      .listFandoms()
      .then((rows) => setKnown(rows.map((r) => r.name)))
      .catch(() => setKnown([]));
  }, [open, detail]);

  const save = async () => {
    if (!title.trim()) {
      setError('A fic needs a title.');
      return;
    }
    const url = link.trim();
    const moved = site !== detail.site || url !== (detail.source_url ?? '');
    if (moved && url && !siteOfLink(url)) {
      setError('The link must be a story on AO3 or FF.net.');
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await api.updateFic(detail.id, {
        title: title.trim(),
        author: author.trim(),
        fandoms: withTyped(fandoms, fandomInput),
        pairing: joinPairings(withTyped(pairings, pairingInput, tidyPairing)),
        fic_status: status,
        summary: summary.trim() || null,
        ...(moved ? { source: { site, url: url || null } } : {}),
      });
      await onSaved('Details saved.');
    } catch (e) {
      setError(errorText(e, 'The details could not be saved. Try again.'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} title="Edit details" full>
      <form
        className="flex flex-col gap-6"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        {error && <Notice>{error}</Notice>}
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-title" className="text-sm text-muted lg:text-base">
            Title
          </label>
          <input id="ed-title" value={title} onChange={(e) => setTitle(e.target.value)} className={fieldCls} />
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-author" className="text-sm text-muted lg:text-base">
            Author
          </label>
          <input id="ed-author" value={author} onChange={(e) => setAuthor(e.target.value)} className={fieldCls} />
        </div>
        <PillInput id="ed-fandom-input" label="Fandoms" one="fandom" values={fandoms} onChange={setFandoms} text={fandomInput} onText={setFandomInput} known={known} />
        <PillInput
          id="ed-pairing"
          label="Pairings"
          one="pairing"
          values={pairings}
          onChange={setPairings}
          text={pairingInput}
          onText={setPairingInput}
          known={knownPairings}
          tidy={tidyPairing}
        />
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-status" className="text-sm text-muted lg:text-base">
            Story
          </label>
          <Picker
            id="ed-status"
            value={status}
            onChange={setStatus}
            choices={(['finished', 'ongoing', 'abandoned', 'unknown'] as const).map((s) => ({ value: s, label: FIC_STATUS_LABEL[s] }))}
            className="w-full !rounded-lg !px-3"
          />
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-site" className="text-sm text-muted lg:text-base">
            Source
          </label>
          <Picker
            id="ed-site"
            value={site}
            onChange={(next) => {
              setSite(next);
              // A link to the other site no longer says where the fic is from.
              if (link && siteOfLink(link) !== next) setLink('');
            }}
            choices={SITES}
            className="w-full !rounded-lg !px-3"
          />
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-link" className="text-sm text-muted lg:text-base">
            Story link
          </label>
          <input
            id="ed-link"
            type="url"
            inputMode="url"
            value={link}
            placeholder="AO3 or FF.net link, if it has one"
            onChange={(e) => {
              setLink(e.target.value);
              setSite(siteOfLink(e.target.value) ?? site);
            }}
            className={fieldCls}
          />
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-summary" className="text-sm text-muted lg:text-base">
            Summary
          </label>
          <textarea
            id="ed-summary"
            rows={5}
            value={summary}
            onChange={(e) => setSummary(e.target.value)}
            className="w-full rounded-lg border border-fieldEdge bg-field px-3 py-2 text-base text-text focus:border-moss focus:outline-none"
          />
        </div>
        <div className="flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
          <button type="button" onClick={onClose} className={btnSecondary}>
            Cancel
          </button>
          <button type="submit" disabled={saving} className={btnPrimary}>
            Save
          </button>
        </div>
      </form>
    </Dialog>
  );
}

