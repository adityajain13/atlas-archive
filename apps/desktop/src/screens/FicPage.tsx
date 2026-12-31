import { useCallback, useEffect, useState } from 'react';
import { Link, useLocation, useNavigate, useParams } from 'react-router-dom';
import { api } from '../api';
import type { FicDetail, ReadingStatus } from '../api/types';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { Cover } from '../components/Cover';
import { Loading } from '../components/Loading';
import { Notice } from '../components/Notice';
import { splitPairings } from '../lib/pairings';
import { btnDangerText, btnGuess, btnLinkText, btnPrimary, btnSecondary, chipCls } from '../components/ui';
import { errorText } from '../lib/errors';
import { exportFileName } from '../lib/fileName';
import { formatNumber, plural } from '../lib/format';
import { FIC_STATUS_LABEL, READING_LABEL, SITE_LABEL } from '../lib/labels';
import { useFetch } from '../state/FetchContext';
import { useImport } from '../state/ImportContext';
import { Elsewhere } from '../components/Elsewhere';
import { sitesToTry } from '../lib/elsewhere';
import { useLibrary } from '../state/LibraryContext';
import { allWith, FactLinks, Fact } from '../components/fic/Facts';
import { WhatWasCut } from '../components/fic/WhatWasCut';
import { EditSheet } from '../components/fic/EditSheet';
import { InSeries } from '../components/fic/InSeries';
import { ShelvesDialog } from '../components/library/ShelvesDialog';
import { Chapters } from '../components/fic/Chapters';
import { FicTypos } from '../components/fic/FicTypos';
import { CheckNow, FindSummary } from '../components/fic/FromSite';
import { useResume } from '../lib/reader/useResume';

// One fic: its cover and facts, its reading status, and the actions on it.
export function FicPage() {
  const { id: idParam } = useParams();
  const id = Number(idParam);
  const navigate = useNavigate();
  const location = useLocation();
  const { fics } = useLibrary();
  const { getElsewhere } = useFetch();
  const { openSheet } = useImport();
  const [detail, setDetail] = useState<FicDetail | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [shelving, setShelving] = useState(false);
  const [cutsOpen, setCutsOpen] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [busy, setBusy] = useState(false);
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

  const progress = detail?.progress ?? null;
  const toReview = detail && !detail.removed ? detail.review_count + detail.typos_unsure : 0;
  const resume = useResume(id, detail);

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
            <FindSummary ficId={id} storyUrl={detail.source_url} onProblem={setActionError} onChanged={load} />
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
          {!detail.removed && detail.site !== 'other' && detail.source_url && <CheckNow ficId={id} site={detail.site} onProblem={setActionError} onChanged={load} />}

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

          {!detail.removed && (
            <div>
              <p className="text-sm text-muted lg:text-base">Shelves</p>
              <div className="flex flex-wrap items-center gap-x-3">
                {detail.shelves.length > 0 && (
                  <span className="text-base">
                    <FactLinks between=", " none="" items={detail.shelves.map((x) => ({ text: x, to: allWith({ shelf: x }) }))} />
                  </span>
                )}
                <button type="button" onClick={() => setShelving(true)} className={btnLinkText}>
                  {detail.shelves.length > 0 ? 'Change' : 'Put on a shelf'}
                </button>
              </div>
            </div>
          )}

          <InSeries detail={detail} />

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

          <FicTypos detail={detail} busy={busy} onProblem={setActionError} onChanged={load} />

          {detail.problems.length > 0 && (
            <ul className="flex flex-col gap-1 text-sm text-muted lg:text-base">
              {detail.problems.map((p) => (
                <li key={p}>{p}</li>
              ))}
            </ul>
          )}
        </div>
      </div>

      <Chapters list={detail.chapter_list} />

      <EditSheet open={editing} detail={detail} onClose={() => setEditing(false)} onSaved={async (msg) => { setEditing(false); setNotice(msg); await load(); }} />
      <ShelvesDialog open={shelving} fics={[detail]} onClose={() => setShelving(false)} />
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
