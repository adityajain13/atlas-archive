import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { api } from '../api';
import type { Decision, FixItem, FixRef, PassageItem } from '../api/types';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { Loading } from '../components/Loading';
import { Fold } from '../components/Fold';
import { NoFandomReview } from '../components/NoFandomReview';
import { Notice } from '../components/Notice';
import { btnGuess, btnLinkText, btnPrimary, btnSecondary } from '../components/ui';
import { errorText } from '../lib/errors';
import { formatNumber, plural, sentences } from '../lib/format';
import { isTyping, POSITION_LABEL } from '../lib/labels';
import { useLibrary } from '../state/LibraryContext';

const keyOf = (item: PassageItem) => `${item.fic_id}:${item.id}`;
// Each part of the line becomes a sentence with one full stop, whether or not the backend wrote one.
const excerpt = (text: string) => (text.length > 60 ? `${text.slice(0, 60).trim()}…` : text);

type Last = { item: PassageItem; decision: Decision } | { accepted: number } | null;

interface ItemProps {
  item: PassageItem;
  index: number;
  focused: boolean;
  expanded: boolean;
  register: (index: number, el: HTMLLIElement | null) => void;
  onFocusItem: (index: number) => void;
  onAnswer: (index: number, decision: Decision) => void;
  onToggleExpand: (key: string) => void;
}

// One unsure part: where it is, the text, why it was flagged, the app's guess, and the two answers.
function ReviewItem({ item, index, focused, expanded, register, onFocusItem, onAnswer, onToggleExpand }: ItemProps) {
  const textRef = useRef<HTMLParagraphElement>(null);
  const [overflows, setOverflows] = useState(false);
  const [showFull, setShowFull] = useState(false);

  useLayoutEffect(() => {
    const el = textRef.current;
    if (!el || showFull) return;
    setOverflows(el.scrollHeight > el.clientHeight + 1);
  }, [item.text, showFull]);

  const guess = item.guess;
  const guessWord = guess === 'cut' ? 'Cut' : guess === 'keep' ? 'Keep' : null;
  const clamped = !showFull && (overflows || item.text.length > 360);

  return (
    <li
      ref={(el) => register(index, el)}
      tabIndex={-1}
      data-index={index}
      onFocus={() => onFocusItem(index)}
      className={`rounded-2xl border bg-surface p-5 focus:outline-none ${focused ? 'border-moss' : 'border-line'}`}
    >
      <p className="text-sm text-muted lg:text-base">
        <span className="font-semibold text-text">{item.fic_title}</span>, {item.chapter}, {POSITION_LABEL[item.position]}
      </p>
      <p ref={textRef} className={`mt-2 text-base text-text lg:text-lg ${clamped ? 'line-clamp-6' : ''}`}>
        {item.text}
      </p>
      {(overflows || showFull) && item.text.length > 360 && (
        <button type="button" onClick={() => setShowFull((v) => !v)} className={`${btnLinkText} mt-1`}>
          {showFull ? 'Show less' : 'Show more'}
        </button>
      )}
      <p className="mt-2 text-sm text-faint">
        {sentences([item.kind, ...item.why]).join(' ')}{' '}
        {guessWord ? (
          <span className="text-mossLight">{sentences([`Guess: ${guessWord.toLowerCase()}`]).join(' ')}</span>
        ) : (
          sentences(['No guess', 'Choose one']).join(' ')
        )}
      </p>
      <div className="mt-4 flex flex-wrap gap-2">
        <button type="button" onClick={() => onAnswer(index, 'cut')} className={guess === 'cut' ? btnGuess : btnSecondary} aria-describedby={`g-${index}`}>
          Cut
        </button>
        <button type="button" onClick={() => onAnswer(index, 'keep')} className={guess === 'keep' ? btnGuess : btnSecondary} aria-describedby={`g-${index}`}>
          Keep
        </button>
        <button type="button" aria-expanded={expanded} onClick={() => onToggleExpand(keyOf(item))} className={btnSecondary}>
          See in chapter
        </button>
      </div>
      <span id={`g-${index}`} className="sr-only">
        {guessWord ? `The app's guess is ${guessWord.toLowerCase()}.` : 'No guess.'}
      </span>
      {expanded && (
        <div className="mt-4 rounded-lg border border-line bg-ink p-4 text-base leading-relaxed text-muted">
          {!item.before && !item.after ? (
            <>
              <p className="my-2 rounded bg-mossDeep px-2 py-1 text-text">{item.text}</p>
              <p className="text-sm text-faint">There is no story text around this part.</p>
            </>
          ) : (
            <>
              {item.before ? <p className="whitespace-pre-line">{item.before}</p> : <p className="text-sm text-faint">The chapter starts here.</p>}
              <p className="my-2 rounded bg-mossDeep px-2 py-1 text-text">{item.text}</p>
              {item.after ? <p className="whitespace-pre-line">{item.after}</p> : <p className="text-sm text-faint">The chapter ends here.</p>}
            </>
          )}
        </div>
      )}
    </li>
  );
}

function isInDialog(): boolean {
  return document.querySelector('[role="dialog"], [role="alertdialog"]') !== null;
}

// The notes to review: keyboard first (up and down move, C cuts, K keeps, Z undoes), with the mouse working too. Only
// mounted on the Notes tab, so its keys do nothing on the Typos tab.
function NotesReview({ ficId, ficTitle }: { ficId: number | undefined; ficTitle: string | undefined }) {
  const { reviewCount } = useLibrary();
  const [items, setItems] = useState<PassageItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [focusIdx, setFocusIdx] = useState(0);
  const [last, setLast] = useState<Last>(null);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const [acceptOpen, setAcceptOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const busyRef = useRef(false);
  const wantFocus = useRef(false);
  const refs = useRef<(HTMLLIElement | null)[]>([]);

  const load = useCallback(async () => {
    try {
      const list = await api.listReview(ficId);
      setItems(list);
      setError(null);
      return list;
    } catch (e) {
      setError(errorText(e, 'The review list could not be read. Try again.'));
      return null;
    }
  }, [ficId]);

  useEffect(() => {
    void load();
  }, [load, reviewCount]);

  const register = useCallback((index: number, el: HTMLLIElement | null) => {
    refs.current[index] = el;
  }, []);

  // Moves focus only when the person moves it with a key or an answer, so the page does not jump on load.
  useEffect(() => {
    if (!wantFocus.current || !items) return;
    wantFocus.current = false;
    refs.current[focusIdx]?.focus();
  }, [focusIdx, items]);

  const focusTo = (index: number, count: number) => {
    const clamped = Math.max(0, Math.min(index, count - 1));
    wantFocus.current = true;
    setFocusIdx(clamped);
  };

  const answer = async (index: number, decision: Decision) => {
    if (!items || busyRef.current) return;
    const item = items[index];
    if (!item) return;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    try {
      await api.answer([{ fic_id: item.fic_id, id: item.id }], decision);
      const next = items.filter((x) => keyOf(x) !== keyOf(item));
      setItems(next);
      setLast({ item, decision });
      // Focus goes to the next item, which takes this one's place. The page does not jump.
      focusTo(index, next.length);
      if (next.length === 0) wantFocus.current = false;
    } catch (e) {
      setError(errorText(e, 'That answer could not be saved. Try again.'));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  const undo = async () => {
    if (busyRef.current || !last) return;
    busyRef.current = true;
    setBusy(true);
    try {
      const undone = await api.undoLastAnswer();
      if (undone) {
        const list = await load();
        if (list && 'item' in last) {
          const at = list.findIndex((x) => keyOf(x) === keyOf(last.item));
          if (at >= 0) focusTo(at, list.length);
        }
      }
      setLast(null);
    } catch (e) {
      setError(errorText(e, 'The last answer could not be undone. Try again.'));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  // Keys act only on the list: never while typing, never under a dialog, never with a modifier.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return;
      if (isTyping(e.target) || isInDialog() || !items) return;
      if (items.length === 0) return;
      switch (e.key) {
        case 'ArrowDown':
          e.preventDefault();
          focusTo(focusIdx + 1, items.length);
          break;
        case 'ArrowUp':
          e.preventDefault();
          focusTo(focusIdx - 1, items.length);
          break;
        case 'c':
        case 'C':
          void answer(focusIdx, 'cut');
          break;
        case 'k':
        case 'K':
          void answer(focusIdx, 'keep');
          break;
        case 'z':
        case 'Z':
          if (last) void undo();
          break;
        default:
          break;
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const toggleExpand = (key: string) =>
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });

  const guessed = (items ?? []).filter((i) => i.guess !== null);
  const guessCuts = guessed.filter((i) => i.guess === 'cut').length;
  const guessKeeps = guessed.length - guessCuts;

  const acceptAll = async () => {
    setAcceptOpen(false);
    if (!items || busyRef.current || guessed.length === 0) return;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    try {
      await api.acceptGuesses(guessed.map((i) => ({ fic_id: i.fic_id, id: i.id })));
      setLast({ accepted: guessed.length });
      await load();
      setFocusIdx(0);
    } catch (e) {
      setError(errorText(e, 'The guesses could not be accepted. Try again.'));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  if (error && items === null) {
    return (
      <div className="flex flex-col gap-4 pt-6">
        <Notice>{error}</Notice>
        <div>
          <button type="button" onClick={() => void load()} className={btnSecondary}>
            Try again
          </button>
        </div>
      </div>
    );
  }
  if (items === null) return <Loading label="Loading the review list" />;

  const count = items.length;
  return (
    <div>
      <header className="mt-6 flex flex-wrap items-start justify-between gap-4">
        <div>
          <p className="text-sm text-muted lg:text-base">
            {ficId !== undefined ? (
              <>
                For {ficTitle ?? 'this fic'}.{' '}
                <Link to="/review" className="text-mossLight hover:underline">
                  Show all parts
                </Link>
              </>
            ) : (
              <>
                {plural(count, 'part', 'parts')} that could be the author or the story. The highlighted choice is the app's guess.
              </>
            )}
          </p>
        </div>
        {guessed.length > 0 && (
          <button type="button" disabled={busy} onClick={() => setAcceptOpen(true)} className={btnPrimary}>
            {guessed.length === 1 ? 'Accept the guess' : `Accept all ${formatNumber(guessed.length)} guesses`}
          </button>
        )}
      </header>

      <div className="mt-4 flex flex-wrap items-center gap-x-4 gap-y-2 text-sm text-faint lg:text-base">
        {last && (
          <p role="status" className="text-text">
            {'accepted' in last ? (
              <>Accepted {formatNumber(last.accepted)} {last.accepted === 1 ? 'guess' : 'guesses'}.</>
            ) : (
              <>
                {last.decision === 'cut' ? 'Cut' : 'Kept'} “{excerpt(last.item.text)}”
              </>
            )}{' '}
            <button type="button" onClick={() => void undo()} disabled={busy} className={btnLinkText}>
              Undo
            </button>
          </p>
        )}
        {count > 0 && <p className="keyboard-hint">Up and down move. C cuts, K keeps, Z undoes.</p>}
      </div>

      {error && items && <Notice className="mt-4">{error}</Notice>}

      {count === 0 ? (
        <div className="mt-8 rounded-2xl border border-line bg-surface p-8 text-center">
          <p className="text-xl font-semibold tracking-tight">Nothing to review</p>
          {ficId !== undefined && (
            <Link to="/review" className={`${btnSecondary} mt-4`}>
              Show all parts
            </Link>
          )}
        </div>
      ) : (
        <ol className="mt-6 flex flex-col gap-3" aria-label="Parts to review">
          {items.map((item, index) => (
            <ReviewItem
              key={keyOf(item)}
              item={item}
              index={index}
              focused={index === focusIdx}
              expanded={expanded.has(keyOf(item))}
              register={register}
              onFocusItem={setFocusIdx}
              onAnswer={(i, d) => void answer(i, d)}
              onToggleExpand={toggleExpand}
            />
          ))}
        </ol>
      )}

      <ConfirmDialog
        open={acceptOpen}
        title={`Accept ${guessed.length} ${guessed.length === 1 ? 'guess' : 'guesses'}?`}
        message={`This cuts ${plural(guessCuts, 'part', 'parts')} and keeps ${plural(guessKeeps, 'part', 'parts')}. Parts with no guess stay here. You can undo the last answer.`}
        confirmLabel={guessed.length === 1 ? 'Accept it' : `Accept all ${formatNumber(guessed.length)}`}
        busy={busy}
        onConfirm={() => void acceptAll()}
        onCancel={() => setAcceptOpen(false)}
      />
    </div>
  );
}

type ReviewTab = 'notes' | 'typos' | 'fandoms';

// Shows the Notes or the Typos list under one heading. The tab is kept in the address (?tab=typos), and ?fic= still
// narrows either list to one fic.
export function Review() {
  const [params, setParams] = useSearchParams();
  const asked = params.get('tab');
  const tab: ReviewTab = asked === 'typos' || asked === 'fandoms' ? asked : 'notes';
  const ficParam = params.get('fic');
  const ficId = ficParam && /^\d+$/.test(ficParam) ? Number(ficParam) : undefined;
  const { fics, reviewCount, typosCount, noFandomCount } = useLibrary();
  const ficTitle = useMemo(() => fics?.find((f) => f.id === ficId)?.title, [fics, ficId]);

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

  const pick = (next: ReviewTab) => {
    setParams((prev) => {
      const out = new URLSearchParams(prev);
      if (next === 'notes') out.delete('tab');
      else out.set('tab', next);
      return out;
    });
  };

  return (
    <div>
      <div className="flex flex-wrap items-end justify-between gap-3">
        <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Review</h1>
        <button type="button" disabled={exporting} onClick={() => void exportAnswers()} className={btnSecondary}>
          {exporting ? 'Making the file' : 'Export answers'}
        </button>
      </div>
      {exported && (
        <p role="status" className="mt-3 text-sm text-muted lg:text-base">
          {exported}
        </p>
      )}
      <div role="tablist" aria-label="What to review" className="mt-4 flex gap-1 border-b border-line">
        <ReviewTabButton id="notes" selected={tab === 'notes'} count={reviewCount} onPick={pick}>
          Notes
        </ReviewTabButton>
        <ReviewTabButton id="typos" selected={tab === 'typos'} count={typosCount} onPick={pick}>
          Typos
        </ReviewTabButton>
        {(noFandomCount > 0 || tab === 'fandoms') && (
          <ReviewTabButton id="fandoms" selected={tab === 'fandoms'} count={noFandomCount} onPick={pick}>
            Fandom
          </ReviewTabButton>
        )}
      </div>
      <div role="tabpanel" id="review-panel" aria-labelledby={`review-tab-${tab}`}>
        {tab === 'notes' && <NotesReview ficId={ficId} ficTitle={ficTitle} />}
        {tab === 'typos' && <TyposReview ficId={ficId} ficTitle={ficTitle} />}
        {tab === 'fandoms' && <NoFandomReview ficId={ficId} />}
      </div>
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
      aria-selected={selected}
      aria-controls="review-panel"
      tabIndex={selected ? 0 : -1}
      onClick={() => onPick(id)}
      className={`-mb-px inline-flex min-h-11 shrink-0 items-center gap-1.5 whitespace-nowrap border-b-2 px-3 text-base sm:gap-2 sm:px-4 ${
        selected ? 'border-moss text-text' : 'border-transparent text-muted hover:text-text'
      }`}
    >
      {children}
      {count > 0 && <span className="tabular-nums text-sm text-mossLight">{formatNumber(count)}</span>}
    </button>
  );
}

// Typos are shown in this many rows per section, then "Show more".
const TYPO_PAGE = 50;

// The Typos list (spec-typos.md): unsure fixes to answer, fixes the app made by itself, and the person's own edits.
function TyposReview({ ficId, ficTitle }: { ficId: number | undefined; ficTitle: string | undefined }) {
  const [items, setItems] = useState<FixItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [last, setLast] = useState<{ text: string } | null>(null);
  const [limits, setLimits] = useState<Record<string, number>>({});

  const load = useCallback(async () => {
    try {
      const list = await api.fixesList(ficId);
      setItems(list);
      setError(null);
      return list;
    } catch (e) {
      setError(errorText(e, 'The typos could not be read. Try again.'));
      return null;
    }
  }, [ficId]);

  const { typosCount } = useLibrary();
  useEffect(() => {
    void load();
  }, [load, typosCount]);

  // Rows that are answered leave the list at once. If the backend refuses, the list is read again, which puts them back.
  // The list is read again after each change, so the screen shows what the backend holds. A failure is shown after that
  // read, which would otherwise clear it.
  const answerFixes = async (refs: FixRef[], apply: boolean, text: string) => {
    const gone = new Set(refs.map((r) => `${r.fic_id}:${r.key}`));
    setItems((prev) => prev && prev.filter((i) => !gone.has(`${i.fic_id}:${i.key}`)));
    setError(null);
    let failure: string | null = null;
    try {
      await api.fixesAnswer(refs, apply);
      setLast({ text });
    } catch (e) {
      failure = errorText(e, 'That answer could not be saved. Try again.');
    }
    await load();
    if (failure) setError(failure);
  };

  const undo = async () => {
    setLast(null);
    let failure: string | null = null;
    try {
      await api.undoLastAnswer();
    } catch (e) {
      failure = errorText(e, 'The last answer could not be undone. Try again.');
    }
    await load();
    if (failure) setError(failure);
  };

  const removeEdit = async (item: FixItem) => {
    setItems((prev) => prev && prev.filter((i) => !(i.fic_id === item.fic_id && i.key === item.key)));
    setError(null);
    let failure: string | null = null;
    try {
      await api.editRemove(item.fic_id, item.key);
    } catch (e) {
      failure = errorText(e, 'That edit could not be removed. Try again.');
    }
    await load();
    if (failure) setError(failure);
  };

  const groups = useMemo(() => {
    const byFic = new Map<number, { title: string; unsure: FixItem[]; fixed: FixItem[]; edits: FixItem[] }>();
    for (const item of items ?? []) {
      let g = byFic.get(item.fic_id);
      if (!g) {
        g = { title: item.fic_title, unsure: [], fixed: [], edits: [] };
        byFic.set(item.fic_id, g);
      }
      // Answered fixes and undone sure fixes are not listed here.
      if (item.kind === 'mine') g.edits.push(item);
      else if (item.state === 'unsure' && !item.answered) g.unsure.push(item);
      else if (item.sure && item.state === 'fixed' && !item.answered) g.fixed.push(item);
    }
    return [...byFic.entries()].map(([id, g]) => ({ id, ...g })).filter((g) => g.unsure.length + g.fixed.length + g.edits.length > 0);
  }, [items]);

  if (error && items === null) {
    return (
      <div className="flex flex-col gap-4 pt-6">
        <Notice>{error}</Notice>
        <div>
          <button type="button" onClick={() => void load()} className={btnSecondary}>
            Try again
          </button>
        </div>
      </div>
    );
  }
  if (items === null) return <Loading label="Loading the typos" />;

  const limitOf = (key: string) => limits[key] ?? TYPO_PAGE;
  const showMore = (key: string) => setLimits((prev) => ({ ...prev, [key]: limitOf(key) + TYPO_PAGE }));

  return (
    <div className="mt-6">
      {ficId !== undefined && (
        <p className="text-sm text-muted lg:text-base">
          For {ficTitle ?? 'this fic'}.{' '}
          <Link to="/review?tab=typos" className="text-mossLight hover:underline">
            Show all typos
          </Link>
        </p>
      )}

      {last && (
        <p role="status" className="mt-4 text-base text-text">
          {last.text}{' '}
          <button type="button" onClick={() => void undo()} className={btnLinkText}>
            Undo
          </button>
        </p>
      )}
      {error && <Notice className="mt-4">{error}</Notice>}

      {groups.length === 0 ? (
        <div className="mt-8 rounded-2xl border border-line bg-surface p-8 text-center">
          <p className="text-xl font-semibold tracking-tight">No typos to look at.</p>
        </div>
      ) : (
        groups.map((g) => {
          const unsureKey = `${g.id}:unsure`;
          const fixedKey = `${g.id}:fixed`;
          const editKey = `${g.id}:edits`;
          return (
            <section key={g.id} aria-labelledby={`typos-fic-${g.id}`} className="mt-8 first:mt-6">
              <h2 id={`typos-fic-${g.id}`} className="text-xl font-semibold tracking-tight lg:text-2xl">
                {g.title}
              </h2>

              {g.unsure.length > 0 && (
                <div className="mt-4">
                  <h3 className="text-sm font-medium uppercase tracking-wider text-muted">Not sure</h3>
                  <ul className="mt-3 flex flex-col gap-3">
                    {g.unsure.slice(0, limitOf(unsureKey)).map((item) => (
                      <li key={item.key} className="rounded-2xl border border-line bg-surface p-4">
                        <p className="text-base text-text">
                          {item.before}
                          <mark className="rounded bg-mossDeep text-mossLight">{item.old}</mark>
                          {item.after}
                        </p>
                        <p className="mt-2 text-sm text-muted">Change to “{item.new}”?</p>
                        <div className="mt-3 flex flex-wrap gap-2">
                          <button
                            type="button"
                            className={btnGuess}
                            onClick={() => void answerFixes([{ fic_id: item.fic_id, key: item.key }], true, 'Changed.')}
                          >
                            Change
                          </button>
                          <button
                            type="button"
                            className={btnSecondary}
                            onClick={() => void answerFixes([{ fic_id: item.fic_id, key: item.key }], false, 'Left as it was.')}
                          >
                            Leave it
                          </button>
                        </div>
                      </li>
                    ))}
                  </ul>
                  {g.unsure.length > limitOf(unsureKey) && (
                    <button type="button" onClick={() => showMore(unsureKey)} className={`${btnLinkText} mt-3`}>
                      Show more
                    </button>
                  )}
                </div>
              )}

              {g.fixed.length > 0 && (
                <Fold label="Fixed by itself" count={g.fixed.length} className="mt-6">
                  <ul className="mt-3 flex flex-col gap-3">
                    {g.fixed.slice(0, limitOf(fixedKey)).map((item) => (
                      <li key={item.key} className="rounded-2xl border border-line bg-surface p-4">
                        <p className="text-sm text-muted">
                          “{item.old}” to “{item.new}”
                        </p>
                        <p className="mt-2 text-base text-text">
                          {item.before}
                          <mark className="rounded bg-mossDeep text-mossLight">{item.new}</mark>
                          {item.after}
                        </p>
                        <div className="mt-3">
                          <button
                            type="button"
                            className={btnSecondary}
                            onClick={() => void answerFixes([{ fic_id: item.fic_id, key: item.key }], false, 'Put back.')}
                          >
                            Undo
                          </button>
                        </div>
                      </li>
                    ))}
                  </ul>
                  {g.fixed.length > limitOf(fixedKey) && (
                    <button type="button" onClick={() => showMore(fixedKey)} className={`${btnLinkText} mt-3`}>
                      Show more
                    </button>
                  )}
                </Fold>
              )}
              {g.fixed.length > 0 && (
                <button
                  type="button"
                  className={`${btnLinkText} mt-3`}
                  onClick={() =>
                    void answerFixes(
                      g.fixed.map((i) => ({ fic_id: i.fic_id, key: i.key })),
                      true,
                      'Marked as fine.',
                    )
                  }
                >
                  These are fine
                </button>
              )}

              {g.edits.length > 0 && (
                <div className="mt-6">
                  <h3 className="text-sm font-medium uppercase tracking-wider text-muted">Your edits</h3>
                  <ul className="mt-3 flex flex-col gap-3">
                    {g.edits.slice(0, limitOf(editKey)).map((item) => (
                      <li key={item.key} className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-line bg-surface p-4">
                        <p className="text-base text-text">
                          “{item.old}” to “{item.new}”
                          {item.places > 1 && <span className="text-sm text-muted"> · {plural(item.places, 'place', 'places')}</span>}
                        </p>
                        <button type="button" className={btnSecondary} onClick={() => void removeEdit(item)}>
                          Undo
                        </button>
                      </li>
                    ))}
                  </ul>
                  {g.edits.length > limitOf(editKey) && (
                    <button type="button" onClick={() => showMore(editKey)} className={`${btnLinkText} mt-3`}>
                      Show more
                    </button>
                  )}
                </div>
              )}
            </section>
          );
        })
      )}
    </div>
  );
}
