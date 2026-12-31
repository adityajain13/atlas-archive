import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useLocation, useNavigate, useSearchParams } from 'react-router-dom';
import { api } from '../api';
import { NoFandomReview } from '../components/NoFandomReview';
import { NotesReview } from '../components/review/NotesReview';
import type { OnLeft, ReviewTab } from '../components/review/shared';
import { TyposReview } from '../components/review/TyposReview';
import { Saving } from '../components/Spinner';
import { btnLinkText, btnSecondary } from '../components/ui';
import { errorText } from '../lib/errors';
import { formatNumber } from '../lib/format';
import { allSaved } from '../lib/saveQueue';
import { useSwipeTabs } from '../lib/useSwipeTabs';
import { useLibrary } from '../state/LibraryContext';

// How long the pile of books stands before the person is back at the fic, and a finished list before the next one.
const DONE_MS = 1500;
const NEXT_MS = 500;
const TAB_LABEL: Record<ReviewTab, string> = { notes: 'Notes', typos: 'Typos', fandoms: 'Fandom' };

// Shows the Notes or the Typos list under one heading. The tab is kept in the address (?tab=typos). With ?fic= it is the
// review of one fic, reached from its page: only its parts and counts, and back to the fic when they are done.
export function Review() {
  const [params, setParams] = useSearchParams();
  const asked = params.get('tab');
  const tab: ReviewTab = asked === 'typos' || asked === 'fandoms' ? asked : 'notes';
  const ficParam = params.get('fic');
  const ficId = ficParam && /^\d+$/.test(ficParam) ? Number(ficParam) : undefined;
  const { fics, reviewCount, typosCount, noFandomCount } = useLibrary();
  const fic = useMemo(() => fics?.find((f) => f.id === ficId), [fics, ficId]);
  const navigate = useNavigate();
  const { state } = useLocation();
  const cameFromFic = (state as { fromFic?: boolean } | null)?.fromFic === true;

  const [exporting, setExporting] = useState(false);
  const [exported, setExported] = useState<string | null>(null);
  const exportAnswers = async () => {
    setExporting(true);
    setExported(null);
    try {
      if (await api.exportAnswers()) setExported('Answers saved.');
    } catch (e) {
      setExported(errorText(e, 'The answers could not be saved. Try again.'));
    } finally {
      setExporting(false);
    }
  };

  const pick = useCallback(
    (next: ReviewTab) => {
      setParams((prev) => {
        const out = new URLSearchParams(prev);
        if (next === 'notes') out.delete('tab');
        else out.set('tab', next);
        return out;
        // A tab is not a step back: back leaves the review.
      }, { replace: true, state });
    },
    [setParams, state],
  );

  // What is left of this fic, as its lists have it: they know of an answer before it is saved.
  const [seen, setSeen] = useState<Partial<Record<ReviewTab, number>>>({});
  const onLeft = useCallback<OnLeft>((t, n) => setSeen((prev) => (prev[t] === n ? prev : { ...prev, [t]: n })), []);
  useEffect(() => setSeen({}), [ficId]);
  const all: Record<ReviewTab, number> =
    ficId === undefined
      ? { notes: reviewCount, typos: typosCount, fandoms: noFandomCount }
      : {
          notes: seen.notes ?? fic?.review_count ?? 0,
          typos: seen.typos ?? fic?.typos_unsure ?? 0,
          fandoms: fic && fic.fandoms.length === 0 ? 1 : 0,
        };
  const withFandom = all.fandoms > 0 || tab === 'fandoms';
  const tabs = useMemo<ReviewTab[]>(() => (withFandom ? ['notes', 'typos', 'fandoms'] : ['notes', 'typos']), [withFandom]);
  const stripRef = useRef<HTMLDivElement>(null);
  const under = useCallback(() => {
    const el = stripRef.current;
    return el ? parseFloat(getComputedStyle(el).top) + el.offsetHeight : 0;
  }, []);
  const swipe = useSwipeTabs(tabs, tab, pick, under);

  // A fic's parts are done: on to its next list, or back to the fic. Only when the list ran out while it was looked at, so
  // that one opened to look at its fixes stays open. An Undo in the meantime brings a part back, and stops it.
  const back = useCallback(() => {
    if (cameFromFic) navigate(-1);
    else navigate(`/fic/${ficId}`, { replace: true });
  }, [cameFromFic, ficId, navigate]);
  const tabDone = tab !== 'fandoms' && all[tab] === 0;
  const hadParts = useRef<ReviewTab | null>(null);
  useEffect(() => {
    if (tab !== 'fandoms' && all[tab] > 0) hadParts.current = tab;
    else if (hadParts.current !== tab) hadParts.current = null;
  }, [tab, all]);
  useEffect(() => {
    hadParts.current = null;
  }, [ficId]);
  const nextTab: ReviewTab | null = all.notes > 0 ? 'notes' : all.typos > 0 ? 'typos' : null;
  const go = useRef(swipe.go);
  go.current = swipe.go;
  useEffect(() => {
    if (ficId === undefined || !tabDone || hadParts.current !== tab) return;
    let live = true;
    const t = setTimeout(
      () => {
        if (nextTab) go.current(nextTab);
        // The fic's page shows the new counts when it opens.
        else void allSaved().then(() => live && back());
      },
      nextTab ? NEXT_MS : DONE_MS,
    );
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [ficId, tab, tabDone, nextTab, back]);

  return (
    <div>
      {ficId !== undefined && (
        <button type="button" onClick={back} className={`${btnLinkText} -mt-2 mb-2`}>
          Back to the fic
        </button>
      )}
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Review</h1>
          {fic && <p className="mt-2 break-words text-base text-muted lg:text-lg">{fic.title}</p>}
        </div>
        {ficId === undefined && <button type="button" disabled={exporting} onClick={() => void exportAnswers()} className={btnSecondary}>
          {exporting ? 'Making the file' : 'Export answers'}
        </button>}
      </div>
      {exported && (
        <p role="status" className="mt-3 text-sm text-muted lg:text-base">
          {exported}
        </p>
      )}
      {/* The tabs stay in sight while the list is scrolled, so that a swipe shows where it goes. */}
      <div ref={stripRef} data-review-tabs className="sticky top-[calc(61px+var(--strip,0px))] z-20 -mx-6 mt-4 bg-ink px-6 lg:-mx-10 lg:px-10">
        <div ref={swipe.strip} role="tablist" aria-label="What to review" className="relative flex gap-1 border-b border-line">
          {tabs.map((t) => (
            <ReviewTabButton key={t} id={t} selected={tab === t} count={all[t]} onPick={swipe.go}>
              {TAB_LABEL[t]}
            </ReviewTabButton>
          ))}
          <span ref={swipe.line} aria-hidden="true" className="absolute -bottom-px left-0 h-0.5 w-px origin-left bg-moss" />
        </div>
      </div>
      <div {...swipe.area} className="relative -mx-6 touch-pan-y overflow-x-clip lg:-mx-10">
        {tabs.filter(swipe.shown).map((t) => (
          <div key={t} ref={swipe.panel(t)} role="tabpanel" id={`review-panel-${t}`} aria-labelledby={`review-tab-${t}`} className={`px-6 lg:px-10 ${t === tab ? '' : 'hidden'}`}>
            {t === 'notes' && <NotesReview active={t === tab} ficId={ficId} onLeft={onLeft} />}
            {t === 'typos' && <TyposReview active={t === tab} ficId={ficId} onLeft={onLeft} />}
            {t === 'fandoms' && <NoFandomReview ficId={ficId} onLeft={onLeft} />}
          </div>
        ))}
      </div>
      <Saving />
    </div>
  );
}

function ReviewTabButton({
  id,
  selected,
  count,
  onPick,
  children,
}: {
  id: ReviewTab;
  selected: boolean;
  count: number;
  onPick: (tab: ReviewTab) => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      role="tab"
      id={`review-tab-${id}`}
      data-tab={id}
      aria-selected={selected}
      aria-controls={`review-panel-${id}`}
      tabIndex={selected ? 0 : -1}
      onClick={() => onPick(id)}
      className={`inline-flex min-h-11 shrink-0 items-center gap-1.5 whitespace-nowrap px-3 text-base sm:gap-2 sm:px-4 ${
        selected ? 'text-text' : 'text-muted hover:text-text'
      }`}
    >
      {children}
      {count > 0 && <span key={count} className="count-pop tabular-nums text-sm text-mossLight">{formatNumber(count)}</span>}
    </button>
  );
}
