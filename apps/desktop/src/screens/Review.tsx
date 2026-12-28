import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { api } from '../api';
import type { Decision, FixItem, FixRef, PassageItem } from '../api/types';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { Loading } from '../components/Loading';
import { AllDone } from '../components/AllDone';
import { Scratch } from '../components/Scratch';
import { Saving, Spinner } from '../components/Spinner';
import { slideAway } from '../lib/motion';
import { allSaved, isSaving, readList, save, takeBack } from '../lib/saveQueue';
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
        {item.chapter}, {POSITION_LABEL[item.position]}
      </p>
      <p ref={textRef} className={`mt-2 text-base text-text lg:text-lg ${clamped ? 'line-clamp-6' : ''}`}>
        <span data-note>{item.text}</span>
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

// The parts of one story together, the stories in the order they first come.
function byStory(list: PassageItem[]): PassageItem[] {
  const groups = new Map<number, PassageItem[]>();
  for (const item of list) {
    const g = groups.get(item.fic_id);
    if (g) g.push(item);
    else groups.set(item.fic_id, [item]);
  }
  return [...groups.values()].flat();
}

// The names of the rows in the save queue.
const noteKey = (i: PassageItem) => `note:${keyOf(i)}`;
const fixKey = (i: { fic_id: number; key: string }) => `fix:${i.fic_id}:${i.key}`;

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
  // Whose guesses are being accepted: every story's, or one's.
  const [acceptFor, setAcceptFor] = useState<number | 'all' | null>(null);
  const [busy, setBusy] = useState(false);
  const busyRef = useRef(false);
  const wantFocus = useRef(false);
  const refs = useRef<(HTMLLIElement | null)[]>([]);
  // A row on its way out. The app says that the library changed as soon as the answer is saved, and a list read then
  // waits for the row, or it would vanish halfway.
  const leavingRef = useRef<Promise<void>>(Promise.resolve());

  const load = useCallback(async () => {
    try {
      const list = byStory(await readList(() => api.listReview(ficId), noteKey, () => leavingRef.current));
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

  const itemsRef = useRef(items);
  itemsRef.current = items;

  const answer = async (index: number, decision: Decision) => {
    const item = items?.[index];
    if (!item || busyRef.current || isSaving(noteKey(item))) return;
    setError(null);
    const pick = { fic_id: item.fic_id, id: item.id, decision };
    save({
      keys: [noteKey(item)],
      run: () => api.answer([{ fic_id: item.fic_id, id: item.id }], decision),
      together: { kind: 'notes', value: pick, run: (picks: (typeof pick)[]) => api.answerEach(picks) },
    }).catch(async (e) => {
      // It is on the list again after this read.
      await load();
      setLast(null);
      setError(errorText(e, 'That answer could not be saved. Try again.'));
    });
    setLast({ item, decision });
    // The note leaves while the answer is saved. A cut note is struck through first.
    const row = refs.current[index] ?? null;
    if (decision === 'cut') row?.querySelector('[data-note]')?.classList.add('cut-through');
    const leaving = slideAway(row, decision === 'cut' ? 'left' : 'right', decision === 'cut' ? 110 : 0);
    leavingRef.current = Promise.all([leavingRef.current, leaving]).then(() => undefined);
    await leaving;
    const now = itemsRef.current ?? [];
    const at = now.findIndex((x) => keyOf(x) === keyOf(item));
    if (at < 0) return;
    const next = now.filter((x) => keyOf(x) !== keyOf(item));
    itemsRef.current = next;
    setItems(next);
    // Focus goes to the next item, which takes this one's place. The page does not jump.
    focusTo(at, next.length);
    if (next.length === 0) wantFocus.current = false;
  };

  const undo = async () => {
    if (busyRef.current || !last) return;
    busyRef.current = true;
    setBusy(true);
    try {
      // An answer still waiting to be saved is only taken off the queue.
      let undone = 'item' in last && takeBack();
      if (!undone) {
        await allSaved();
        undone = await api.undoLastAnswer();
      }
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
  const stories = useMemo(() => {
    const out: { id: number; title: string; from: number; items: PassageItem[] }[] = [];
    (items ?? []).forEach((item, i) => {
      const g = out[out.length - 1];
      if (g && g.id === item.fic_id) g.items.push(item);
      else out.push({ id: item.fic_id, title: item.fic_title, from: i, items: [item] });
    });
    return out;
  }, [items]);
  const accepting = acceptFor === null || acceptFor === 'all' ? guessed : guessed.filter((i) => i.fic_id === acceptFor);
  const guessCuts = accepting.filter((i) => i.guess === 'cut').length;
  const guessKeeps = accepting.length - guessCuts;

  const acceptAll = async () => {
    setAcceptFor(null);
    if (!items || busyRef.current || accepting.length === 0) return;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    try {
      await allSaved();
      await api.acceptGuesses(accepting.map((i) => ({ fic_id: i.fic_id, id: i.id })));
      setLast({ accepted: accepting.length });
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
          <button type="button" disabled={busy} onClick={() => setAcceptFor('all')} className={`${btnPrimary} gap-2`}>
            {busy && <Spinner />}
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
        <AllDone title="Nothing to review">
          {ficId !== undefined && (
            <Link to="/review" className={`${btnSecondary} mt-4`}>
              Show all parts
            </Link>
          )}
        </AllDone>
      ) : (
        stories.map((g) => {
          const mine = g.items.filter((i) => i.guess !== null).length;
          return (
            <section key={g.id} aria-labelledby={`notes-fic-${g.id}`} className="mt-8 first:mt-6">
              <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
                <h2 id={`notes-fic-${g.id}`} className="min-w-0 text-xl font-semibold tracking-tight lg:text-2xl">
                  {g.title} <span className="count-pop text-sm font-normal tabular-nums tracking-normal text-mossLight" key={g.items.length}>{formatNumber(g.items.length)}</span>
                </h2>
                {stories.length > 1 && mine > 1 && (
                  <button type="button" disabled={busy} onClick={() => setAcceptFor(g.id)} className={btnLinkText}>
                    Accept these {formatNumber(mine)} guesses
                  </button>
                )}
              </div>
              <ol className="mt-3 flex flex-col gap-3" aria-label={`Parts to review in ${g.title}`}>
                {g.items.map((item, i) => {
                  const index = g.from + i;
                  return (
                    <ReviewItem
                      key={keyOf(item)}
                      item={item}
                      index={index}
                      focused={index === focusIdx}
                      expanded={expanded.has(keyOf(item))}
                      register={register}
                      onFocusItem={setFocusIdx}
                      onAnswer={(at, d) => void answer(at, d)}
                      onToggleExpand={toggleExpand}
                    />
                  );
                })}
              </ol>
            </section>
          );
        })
      )}

      <ConfirmDialog
        open={acceptFor !== null}
        title={`Accept ${accepting.length} ${accepting.length === 1 ? 'guess' : 'guesses'}?`}
        message={`This cuts ${plural(guessCuts, 'part', 'parts')} and keeps ${plural(guessKeeps, 'part', 'parts')}. Parts with no guess stay here. You can undo the last answer.`}
        confirmLabel={accepting.length === 1 ? 'Accept it' : `Accept all ${formatNumber(accepting.length)}`}
        busy={busy}
        onConfirm={() => void acceptAll()}
        onCancel={() => setAcceptFor(null)}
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

  // The line under the chosen tab, which slides to the next one. The counts change the widths, so it is measured after
  // every render.
  const tabs = useRef<HTMLDivElement>(null);
  const [line, setLine] = useState<{ left: number; width: number } | null>(null);
  useLayoutEffect(() => {
    const el = tabs.current?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (el && (line?.left !== el.offsetLeft || line.width !== el.offsetWidth)) setLine({ left: el.offsetLeft, width: el.offsetWidth });
  });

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
      <div ref={tabs} role="tablist" aria-label="What to review" className="relative mt-4 flex gap-1 border-b border-line">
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
        {line && <span aria-hidden="true" className="absolute -bottom-px h-0.5 bg-moss transition-[left,width] duration-200 ease-out" style={line} />}
      </div>
      <div role="tabpanel" id="review-panel" aria-labelledby={`review-tab-${tab}`}>
        {tab === 'notes' && <NotesReview ficId={ficId} ficTitle={ficTitle} />}
        {tab === 'typos' && <TyposReview ficId={ficId} ficTitle={ficTitle} />}
        {tab === 'fandoms' && <NoFandomReview ficId={ficId} />}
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
      aria-selected={selected}
      aria-controls="review-panel"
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

// Typos are shown in this many rows per section, then "Show more".
const TYPO_PAGE = 50;

// The Typos list (spec-typos.md): unsure fixes to answer, fixes the app made by itself, and the person's own edits.
function TyposReview({ ficId, ficTitle }: { ficId: number | undefined; ficTitle: string | undefined }) {
  const [items, setItems] = useState<FixItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [last, setLast] = useState<{ text: string } | null>(null);
  const [limits, setLimits] = useState<Record<string, number>>({});
  // A row on its way out. The app says that the library changed as soon as the answer is saved, and a list read then
  // waits for the row, or it would vanish halfway.
  const leavingRef = useRef<Promise<void>>(Promise.resolve());

  const load = useCallback(async () => {
    try {
      const list = await readList(() => api.fixesList(ficId), fixKey, () => leavingRef.current);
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
  const answerFixes = async (refs: FixRef[], apply: boolean, text: string, from?: HTMLElement) => {
    // The row slides off while the answer is saved. `from` is the button that was pressed in it.
    await takeOff(refs, () => api.fixesAnswer(refs, apply), 'That answer could not be saved. Try again.', from, apply ? 'right' : 'left');
    setLast({ text });
  };

  const takeOff = async (refs: FixRef[], run: () => Promise<unknown>, problem: string, from: HTMLElement | undefined, side: 'left' | 'right') => {
    if (refs.some((x) => isSaving(fixKey(x)))) return;
    setError(null);
    const gone = new Set(refs.map(fixKey));
    save({ keys: [...gone], run }).then(
      () => load(),
      async (e) => {
        await load();
        setLast(null);
        setError(errorText(e, problem));
      },
    );
    const leaving = slideAway(from?.closest('li') ?? null, side);
    leavingRef.current = Promise.all([leavingRef.current, leaving]).then(() => undefined);
    await leaving;
    setItems((prev) => prev && prev.filter((i) => !gone.has(fixKey(i))));
  };

  const undo = async () => {
    setLast(null);
    let failure: string | null = null;
    try {
      if (!takeBack()) {
        await allSaved();
        await api.undoLastAnswer();
      }
    } catch (e) {
      failure = errorText(e, 'The last answer could not be undone. Try again.');
    }
    await load();
    if (failure) setError(failure);
  };

  const removeEdit = (item: FixItem, from: HTMLElement) => {
    // The Undo line is for the answer before this one, which is no longer the last.
    setLast(null);
    return takeOff([item], () => api.editRemove(item.fic_id, item.key), 'That edit could not be removed. Try again.', from, 'left');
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
        <AllDone title="No typos to look at." />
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
                          <Scratch old={item.old} next={item.new} />
                          {item.after}
                        </p>
                        <p className="sr-only">Change to “{item.new}”?</p>
                        <div className="mt-3 flex flex-wrap gap-2">
                          <button
                            type="button"
                            className={btnGuess}
                            onClick={(e) => void answerFixes([{ fic_id: item.fic_id, key: item.key }], true, 'Changed.', e.currentTarget)}
                          >
                            Change
                          </button>
                          <button
                            type="button"
                            className={btnSecondary}
                            onClick={(e) => void answerFixes([{ fic_id: item.fic_id, key: item.key }], false, 'Left as it was.', e.currentTarget)}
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
                        <p className="text-base text-text">
                          {item.before}
                          <Scratch old={item.old} next={item.new} />
                          {item.after}
                        </p>
                        <div className="mt-3">
                          <button
                            type="button"
                            className={btnSecondary}
                            onClick={(e) => void answerFixes([{ fic_id: item.fic_id, key: item.key }], false, 'Put back.', e.currentTarget)}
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
                          <Scratch old={item.old} next={item.new} />
                          {item.places > 1 && <span className="text-sm text-muted"> · {plural(item.places, 'place', 'places')}</span>}
                        </p>
                        <button type="button" className={btnSecondary} onClick={(e) => void removeEdit(item, e.currentTarget)}>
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
