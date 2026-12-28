import { memo, startTransition, useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { api } from '../api';
import type { Decision, FixItem, FixRef, PassageItem } from '../api/types';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { Loading } from '../components/Loading';
import { AllDone } from '../components/AllDone';
import { Scratch } from '../components/Scratch';
import { Saving, Spinner } from '../components/Spinner';
import { leave } from '../lib/motion';
import { allSaved, isSaving, keepRows, readList, save, takeBack } from '../lib/saveQueue';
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

// What a row can do. One object for the life of the list, so that a row is drawn again only when it changed itself.
interface RowActions {
  register: (key: string, el: HTMLLIElement | null) => void;
  focus: (key: string) => void;
  answer: (key: string, decision: Decision) => void;
  toggle: (key: string) => void;
}

interface ItemProps {
  item: PassageItem;
  focused: boolean;
  expanded: boolean;
  actions: RowActions;
}

const LONG_TEXT = 360;

// One unsure part: where it is, the text, why it was flagged, the app's guess, and the two answers.
const ReviewItem = memo(function ReviewItem({ item, focused, expanded, actions }: ItemProps) {
  const key = keyOf(item);
  const guessId = useId();
  const rowRef = useRef<HTMLLIElement | null>(null);
  const textRef = useRef<HTMLParagraphElement>(null);
  const [overflows, setOverflows] = useState(false);
  const [showFull, setShowFull] = useState(false);
  const long = item.text.length > LONG_TEXT;

  // A long text is measured when its row comes on the screen. Measuring all of them at the start would lay out the list.
  useEffect(() => {
    const row = rowRef.current;
    if (!row || !long || showFull) return;
    const measure = () => {
      const el = textRef.current;
      if (el) setOverflows(el.scrollHeight > el.clientHeight + 1);
    };
    const onShown = (e: Event) => {
      if (!(e as Event & { skipped?: boolean }).skipped) measure();
    };
    row.addEventListener('contentvisibilityautostatechange', onShown);
    return () => row.removeEventListener('contentvisibilityautostatechange', onShown);
  }, [long, showFull]);

  useEffect(() => {
    actions.register(key, rowRef.current);
    return () => actions.register(key, null);
  }, [actions, key]);

  const guess = item.guess;
  const guessWord = guess === 'cut' ? 'Cut' : guess === 'keep' ? 'Keep' : null;
  const clamped = !showFull && long;

  return (
    <li
      ref={rowRef}
      tabIndex={-1}
      data-row
      data-flip
      onFocus={() => actions.focus(key)}
      className={`long-row rounded-2xl border bg-surface p-5 focus:outline-none ${focused ? 'border-moss' : 'border-line'}`}
    >
      <p className="text-sm text-muted lg:text-base">
        {item.chapter}, {POSITION_LABEL[item.position]}
      </p>
      <p ref={textRef} className={`mt-2 text-base text-text lg:text-lg ${clamped ? 'line-clamp-6' : ''}`}>
        <span data-note>{item.text}</span>
      </p>
      {(overflows || showFull) && long && (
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
        <button type="button" onClick={() => actions.answer(key, 'cut')} className={guess === 'cut' ? btnGuess : btnSecondary} aria-describedby={guessId}>
          Cut
        </button>
        <button type="button" onClick={() => actions.answer(key, 'keep')} className={guess === 'keep' ? btnGuess : btnSecondary} aria-describedby={guessId}>
          Keep
        </button>
        <button type="button" aria-expanded={expanded} onClick={() => actions.toggle(key)} className={btnSecondary}>
          See in chapter
        </button>
      </div>
      <span id={guessId} className="sr-only">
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
});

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

const FIRST_ROWS = 12;

// Reads a list at the start, and again when the library's own count changes. While the person is answering, each saved
// answer changes the count, so the reading waits until that has been still for a moment.
function useReload(load: () => Promise<unknown>, count: number) {
  const done = useRef<unknown>(null);
  useEffect(() => {
    if (done.current !== load) {
      done.current = load;
      void load();
      return;
    }
    const t = setTimeout(() => void load(), 600);
    return () => clearTimeout(t);
  }, [load, count]);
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
  // Whose guesses are being accepted: every story's, or one's.
  const [acceptFor, setAcceptFor] = useState<number | 'all' | null>(null);
  const [busy, setBusy] = useState(false);
  const busyRef = useRef(false);
  const wantFocus = useRef<false | 'show' | 'still'>(false);
  // Goes up with each wish for focus, as the place in the list can be the same as before.
  const [focusAsk, setFocusAsk] = useState(0);
  const rows = useRef(new Map<string, HTMLLIElement>());
  // The first rows are drawn at once and the rest right after, so that a long list opens without a wait.
  const [all, setAll] = useState(false);

  const load = useCallback(async () => {
    try {
      const list = byStory(await readList(() => api.listReview(ficId), noteKey));
      setItems((before) => keepRows(before, list, keyOf));
      setError(null);
      return list;
    } catch (e) {
      setError(errorText(e, 'The review list could not be read. Try again.'));
      return null;
    }
  }, [ficId]);

  useReload(load, reviewCount);

  const ready = items !== null;
  useEffect(() => {
    if (ready) startTransition(() => setAll(true));
  }, [ready]);

  // Moves focus only when the person moves it with a key or an answer, so the page does not jump on load.
  useEffect(() => {
    if (!wantFocus.current || !items) return;
    const item = items[focusIdx];
    // An answered row's place is taken by the next one, which is where the person looks already.
    if (item) rows.current.get(keyOf(item))?.focus({ preventScroll: wantFocus.current === 'still' });
    wantFocus.current = false;
  }, [focusIdx, items, focusAsk]);

  const focusTo = (index: number, count: number, how: 'show' | 'still' = 'show') => {
    const clamped = Math.max(0, Math.min(index, count - 1));
    wantFocus.current = how;
    setFocusAsk((n) => n + 1);
    setFocusIdx(clamped);
  };

  const itemsRef = useRef(items);
  itemsRef.current = items;

  const answer = (key: string, decision: Decision) => {
    const now = itemsRef.current ?? [];
    const at = now.findIndex((x) => keyOf(x) === key);
    const item = now[at];
    if (!item || busyRef.current || isSaving(noteKey(item))) return;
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
    const row = rows.current.get(key) ?? null;
    const next = now.filter((x) => x !== item);
    leave(
      row,
      decision === 'cut' ? 'left' : 'right',
      () => {
        itemsRef.current = next;
        setItems(next);
        setError(null);
        setLast({ item, decision });
        // Focus goes to the next item, which takes this one's place. The page does not jump.
        focusTo(at, next.length, 'still');
        if (next.length === 0) wantFocus.current = false;
      },
      decision === 'cut' ? row?.querySelector('[data-note]') : null,
    );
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
          if (items[focusIdx]) answer(keyOf(items[focusIdx]), 'cut');
          break;
        case 'k':
        case 'K':
          if (items[focusIdx]) answer(keyOf(items[focusIdx]), 'keep');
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

  // The rows keep one set of functions, which always calls the newest ones.
  const newest = useRef({ answer, toggleExpand });
  newest.current = { answer, toggleExpand };
  const actions = useMemo<RowActions>(
    () => ({
      register: (key, el) => void (el ? rows.current.set(key, el) : rows.current.delete(key)),
      focus: (key) => setFocusIdx(Math.max(0, (itemsRef.current ?? []).findIndex((x) => keyOf(x) === key))),
      answer: (key, decision) => newest.current.answer(key, decision),
      toggle: (key) => newest.current.toggleExpand(key),
    }),
    [],
  );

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
        stories.filter((g) => all || g.from < FIRST_ROWS).map((g) => {
          const mine = g.items.filter((i) => i.guess !== null).length;
          return (
            <section key={g.id} aria-labelledby={`notes-fic-${g.id}`} className="mt-8 first:mt-6">
              <div data-flip className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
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
                {(all ? g.items : g.items.slice(0, FIRST_ROWS)).map((item, i) => {
                  const index = g.from + i;
                  return (
                    <ReviewItem
                      key={keyOf(item)}
                      item={item}
                      focused={index === focusIdx}
                      expanded={expanded.has(keyOf(item))}
                      actions={actions}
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
        {line && <span aria-hidden="true" className="absolute -bottom-px left-0 h-0.5 w-px origin-left bg-moss transition-transform duration-200 ease-out" style={{ transform: `translateX(${line.left}px) scaleX(${line.width})` }} />}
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

  const load = useCallback(async () => {
    try {
      const list = await readList(() => api.fixesList(ficId), fixKey);
      setItems((before) => keepRows(before, list, fixKey));
      setError(null);
      return list;
    } catch (e) {
      setError(errorText(e, 'The typos could not be read. Try again.'));
      return null;
    }
  }, [ficId]);

  const { typosCount } = useLibrary();
  useReload(load, typosCount);

  // Rows that are answered leave the list at once. If the backend refuses, the list is read again, which puts them back.
  // A failure is shown after that read, which would otherwise clear it.
  const answerFixes = (refs: FixRef[], apply: boolean, text: string, from?: HTMLElement) =>
    // `from` is the button that was pressed in the row.
    takeOff(refs, () => api.fixesAnswer(refs, apply), 'That answer could not be saved. Try again.', from, apply ? 'right' : 'left', { text });

  // The lists of the other groups can change with an answer, so they are read again when the last one is saved.
  const reading = useRef<ReturnType<typeof setTimeout>>();
  useEffect(() => () => clearTimeout(reading.current), []);

  const takeOff = (
    refs: FixRef[],
    run: () => Promise<unknown>,
    problem: string,
    from: HTMLElement | undefined,
    side: 'left' | 'right',
    said: { text: string } | null,
  ) => {
    if (refs.some((x) => isSaving(fixKey(x)))) return;
    const gone = new Set(refs.map(fixKey));
    save({ keys: [...gone], run }).then(
      () => {
        clearTimeout(reading.current);
        reading.current = setTimeout(() => void load(), 500);
      },
      async (e) => {
        await load();
        setLast(null);
        setError(errorText(e, problem));
      },
    );
    leave(from?.closest('li') ?? null, side, () => {
      setError(null);
      setLast(said);
      setItems((prev) => prev && prev.filter((i) => !gone.has(fixKey(i))));
    });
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

  // The Undo line is for the answer before this one, which is no longer the last: it goes.
  const removeEdit = (item: FixItem, from: HTMLElement) =>
    takeOff([item], () => api.editRemove(item.fic_id, item.key), 'That edit could not be removed. Try again.', from, 'left', null);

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
              <h2 id={`typos-fic-${g.id}`} data-flip className="text-xl font-semibold tracking-tight lg:text-2xl">
                {g.title}
              </h2>

              {g.unsure.length > 0 && (
                <div className="mt-4">
                  <h3 data-flip className="text-sm font-medium uppercase tracking-wider text-muted">Not sure</h3>
                  <ul className="mt-3 flex flex-col gap-3">
                    {g.unsure.slice(0, limitOf(unsureKey)).map((item) => (
                      <li key={item.key} data-flip className="long-row rounded-2xl border border-line bg-surface p-4">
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
                            onClick={(e) => answerFixes([{ fic_id: item.fic_id, key: item.key }], true, 'Changed.', e.currentTarget)}
                          >
                            Change
                          </button>
                          <button
                            type="button"
                            className={btnSecondary}
                            onClick={(e) => answerFixes([{ fic_id: item.fic_id, key: item.key }], false, 'Left as it was.', e.currentTarget)}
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
                      <li key={item.key} data-flip className="long-row rounded-2xl border border-line bg-surface p-4">
                        <p className="text-base text-text">
                          {item.before}
                          <Scratch old={item.old} next={item.new} />
                          {item.after}
                        </p>
                        <div className="mt-3">
                          <button
                            type="button"
                            className={btnSecondary}
                            onClick={(e) => answerFixes([{ fic_id: item.fic_id, key: item.key }], false, 'Put back.', e.currentTarget)}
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
                  data-flip
                  className={`${btnLinkText} mt-3`}
                  onClick={() =>
                    answerFixes(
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
                  <h3 data-flip className="text-sm font-medium uppercase tracking-wider text-muted">Your edits</h3>
                  <ul className="mt-3 flex flex-col gap-3">
                    {g.edits.slice(0, limitOf(editKey)).map((item) => (
                      <li key={item.key} data-flip className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-line bg-surface p-4">
                        <p className="text-base text-text">
                          <Scratch old={item.old} next={item.new} />
                          {item.places > 1 && <span className="text-sm text-muted"> · {plural(item.places, 'place', 'places')}</span>}
                        </p>
                        <button type="button" className={btnSecondary} onClick={(e) => removeEdit(item, e.currentTarget)}>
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
