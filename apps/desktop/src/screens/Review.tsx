import { Fragment, memo, startTransition, useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useLocation, useNavigate, useSearchParams } from 'react-router-dom';
import { api } from '../api';
import type { Decision, FixItem, FixRef, PassageItem } from '../api/types';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { Loading } from '../components/Loading';
import { AllDone } from '../components/AllDone';
import { Scratch } from '../components/Scratch';
import { Saving, Spinner } from '../components/Spinner';
import { glideTo, leave, sweep } from '../lib/motion';
import { allSaved, isSaving, keepRows, readList, save, takeBack } from '../lib/saveQueue';
import { Fold } from '../components/Fold';
import { NoFandomReview } from '../components/NoFandomReview';
import { PickBar, PickBox, pickedCls } from '../components/PickBar';
import { Notice } from '../components/Notice';
import { btnGuess, btnLinkText, btnPrimary, btnSecondary } from '../components/ui';
import { errorText } from '../lib/errors';
import { formatNumber, plural, sentences } from '../lib/format';
import { rowPick, usePicks } from '../lib/usePicks';
import { useSwipeTabs } from '../lib/useSwipeTabs';
import { wordDiff } from '../lib/wordDiff';
import { isTyping, POSITION_LABEL } from '../lib/labels';
import { useLibrary } from '../state/LibraryContext';

const keyOf = (item: PassageItem) => `${item.fic_id}:${item.id}`;
// Each part of the line becomes a sentence with one full stop, whether or not the backend wrote one.
const excerpt = (text: string) => (text.length > 60 ? `${text.slice(0, 60).trim()}…` : text);

type Last = { item: PassageItem; decision: Decision } | { accepted: number } | { many: number; decision: Decision } | null;

// What a row can do. One object for the life of the list, so that a row is drawn again only when it changed itself.
interface RowActions {
  register: (key: string, el: HTMLLIElement | null) => void;
  focus: (key: string) => void;
  answer: (key: string, decision: Decision) => void;
  toggle: (key: string) => void;
  pick: (key: string, run: boolean) => void;
}

interface ItemProps {
  item: PassageItem;
  focused: boolean;
  expanded: boolean;
  picked: boolean;
  actions: RowActions;
}

const LONG_TEXT = 360;

// One unsure part: where it is, the text, why it was flagged, the app's guess, and the two answers.
const ReviewItem = memo(function ReviewItem({ item, focused, expanded, picked, actions }: ItemProps) {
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
      {...rowPick((run) => actions.pick(key, run))}
      className={`long-row relative cursor-pointer rounded-2xl border ${pickedCls(picked)} p-5 focus:outline-none ${focused ? 'border-moss' : 'border-line'}`}
    >
      <PickBox label={`Select ${item.chapter}, ${POSITION_LABEL[item.position]}`} picked={picked} onPick={(run) => actions.pick(key, run)} />
      <p className="pr-10 text-sm text-muted lg:text-base">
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

type ReviewTab = 'notes' | 'typos' | 'fandoms';
// Each list tells how many rows wait for an answer.
type OnLeft = (tab: ReviewTab, n: number) => void;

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

// Accepted guesses leave one after the other, a screenful at a time, each screenful quicker than the last. A long list
// does not hold the person up: after this long, what is left goes at once.
const SWEEP_STEPS = [110, 85, 65, 50, 40];
const SWEEP_MS = 2400;

// How far down the bars reach when the page is scrolled: the app's, and the tabs that stop under it.
function stuckHeight(): number {
  const tabs = document.querySelector<HTMLElement>('[data-review-tabs]');
  return tabs ? (parseFloat(getComputedStyle(tabs).top) || 0) + tabs.offsetHeight : 0;
}

// Those of the rows that can be seen now. The others need no picture of them leaving.
const onScreen = (rows: (HTMLLIElement | undefined)[]) =>
  rows.filter((el): el is HTMLLIElement => {
    if (!el) return false;
    const r = el.getBoundingClientRect();
    return r.bottom > 0 && r.top < window.innerHeight;
  });

function isInDialog(): boolean {
  return document.querySelector('[role="dialog"], [role="alertdialog"]') !== null;
}

// The notes to review: keyboard first (up and down move, C cuts, K keeps, Z undoes), with the mouse working too. Its
// keys work only while its tab is the one shown.
function NotesReview({ active, ficId, onLeft }: { active: boolean; ficId: number | undefined; onLeft: OnLeft }) {
  const { reviewCount } = useLibrary();
  const [items, setItems] = useState<PassageItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [focusIdx, setFocusIdx] = useState(0);
  const [last, setLast] = useState<Last>(null);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  // Whose guesses are being accepted: every story's, or one's.
  const [acceptFor, setAcceptFor] = useState<number | 'all' | null>(null);
  const [busy, setBusy] = useState(false);
  const [sweepOn, setSweepOn] = useState(false);
  const busyRef = useRef(false);
  const wantFocus = useRef<false | 'show' | 'still'>(false);
  // Goes up with each wish for focus, as the place in the list can be the same as before.
  const [focusAsk, setFocusAsk] = useState(0);
  const rows = useRef(new Map<string, HTMLLIElement>());
  // The first rows are drawn at once and the rest right after, so that a long list opens without a wait.
  const [all, setAll] = useState(false);

  // Goes up with each sweep of accepted guesses, and 0 is none. A reading of the list waits for its end, as it would take
  // the rows that have not had their turn.
  const sweeping = useRef(0);
  const readAfter = useRef(false);

  const load = useCallback(async () => {
    try {
      const list = byStory(await readList(() => api.listReview(ficId), noteKey));
      if (sweeping.current) {
        readAfter.current = true;
        return null;
      }
      setItems((before) => keepRows(before, list, keyOf));
      setError(null);
      return list;
    } catch (e) {
      setError(errorText(e, 'The review list could not be read. Try again.'));
      return null;
    }
  }, [ficId]);

  useReload(load, reviewCount);

  const left = items?.length;
  useEffect(() => {
    if (left !== undefined && !sweepOn) onLeft('notes', left);
  }, [left, onLeft, sweepOn]);

  const ready = items !== null;
  useEffect(() => {
    if (ready) startTransition(() => setAll(true));
  }, [ready]);

  // Moves focus only when the person moves it with a key or an answer, so the page does not jump on load.
  useEffect(() => {
    if (!wantFocus.current || !items) return;
    const item = items[focusIdx];
    // An answered row's place is taken by the next one, which is where the person looks already.
    const row = item && rows.current.get(keyOf(item));
    if (row) {
      // The browser's own scrolling for a focus puts one row at the edge and the next in the middle.
      row.focus({ preventScroll: true });
      // The first row brings the top of the page back with it.
      if (wantFocus.current === 'show') glideTo(focusIdx === 0 ? null : row, stuckHeight());
    }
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

  const { picked, pick, clear } = usePicks(() => (itemsRef.current ?? []).map(keyOf));
  const chosen = useMemo(() => (items ?? []).filter((i) => picked.has(keyOf(i))), [items, picked]);

  // The picked rows get one answer, which one Undo takes back.
  const answerPicked = (decision: Decision) => {
    const now = itemsRef.current ?? [];
    const mine = now.filter((x) => picked.has(keyOf(x)) && !isSaving(noteKey(x)));
    if (mine.length === 0 || busyRef.current) return;
    if (mine.length === 1) {
      clear();
      answer(keyOf(mine[0]), decision);
      return;
    }
    save({ keys: mine.map(noteKey), run: () => api.answer(mine.map((x) => ({ fic_id: x.fic_id, id: x.id })), decision) }).catch(async (e) => {
      await load();
      setLast(null);
      setError(errorText(e, 'Those answers could not be saved. Try again.'));
    });
    const gone = new Set(mine);
    const next = now.filter((x) => !gone.has(x));
    const [first = null, ...others] = onScreen(mine.map((x) => rows.current.get(keyOf(x))));
    leave(
      first,
      decision === 'cut' ? 'left' : 'right',
      () => {
        itemsRef.current = next;
        setItems(next);
        setError(null);
        setLast({ many: mine.length, decision });
        clear();
        focusTo(now.indexOf(mine[0]), next.length, 'still');
        if (next.length === 0) wantFocus.current = false;
      },
      null,
      others,
    );
  };

  const undo = async () => {
    if (busyRef.current || !last) return;
    busyRef.current = true;
    setBusy(true);
    try {
      // An answer still waiting to be saved is only taken off the queue.
      sweeping.current = 0;
      let undone = takeBack();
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
      if (!active || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return;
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
          if (chosen.length > 0) answerPicked('cut');
          else if (items[focusIdx]) answer(keyOf(items[focusIdx]), 'cut');
          break;
        case 'k':
        case 'K':
          if (chosen.length > 0) answerPicked('keep');
          else if (items[focusIdx]) answer(keyOf(items[focusIdx]), 'keep');
          break;
        case 'x':
        case 'X':
          if (items[focusIdx]) pick(keyOf(items[focusIdx]), e.shiftKey);
          break;
        case 'Escape':
          clear();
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
      pick,
    }),
    [pick],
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
    const mine = accepting.filter((x) => !isSaving(noteKey(x)));
    setAcceptFor(null);
    if (!items || busyRef.current || mine.length === 0) return;
    setError(null);
    clear();
    setLast({ accepted: mine.length });
    const turn = Date.now();
    sweeping.current = turn;
    setSweepOn(true);
    save({ keys: mine.map(noteKey), run: () => api.acceptGuesses(mine.map((i) => ({ fic_id: i.fic_id, id: i.id }))) }).catch(async (e) => {
      sweeping.current = 0;
      await load();
      setLast(null);
      setError(errorText(e, 'The guesses could not be accepted. Try again.'));
    });

    // The dialog is gone from the screen before the first row goes.
    await new Promise((r) => setTimeout(r, 60));
    const going = new Set(mine.map(keyOf));
    const drop = (keys: Set<string>) => {
      const next = (itemsRef.current ?? []).filter((x) => !keys.has(keyOf(x)));
      itemsRef.current = next;
      setItems(next);
      setFocusIdx(0);
    };
    const start = performance.now();
    for (let n = 0; sweeping.current === turn && performance.now() - start < SWEEP_MS; n += 1) {
      const seen = (itemsRef.current ?? []).filter((x) => going.has(keyOf(x)) && onScreen([rows.current.get(keyOf(x))]).length > 0);
      if (seen.length === 0) break;
      await sweep(
        seen.map((x) => {
          const row = rows.current.get(keyOf(x)) as HTMLLIElement;
          return { row, side: x.guess === 'cut' ? 'left' : 'right', strike: x.guess === 'cut' ? row.querySelector('[data-note]') : null };
        }),
        SWEEP_STEPS[Math.min(n, SWEEP_STEPS.length - 1)],
        () => drop(new Set(seen.map(keyOf))),
      );
    }
    setSweepOn(false);
    // Taken back, or refused, meanwhile: the list was read again.
    if (sweeping.current !== turn) return;
    drop(going);
    sweeping.current = 0;
    if (readAfter.current) {
      readAfter.current = false;
      await load();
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
            {plural(count, 'part', 'parts')} that could be the author or the story. The highlighted choice is the app's guess.
          </p>
        </div>
        {guessed.length > 0 && (
          <button type="button" disabled={busy || sweepOn} onClick={() => setAcceptFor('all')} className={`${btnPrimary} gap-2`}>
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
            ) : 'many' in last ? (
              <>
                {last.decision === 'cut' ? 'Cut' : 'Kept'} {plural(last.many, 'part', 'parts')}.
              </>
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
        {count > 0 && <p className="keyboard-hint">Up and down move. C cuts, K keeps, X selects, Z undoes.</p>}
      </div>

      {error && items && <Notice className="mt-4">{error}</Notice>}

      {count === 0 ? (
        // After the last of the accepted ones has left the screen.
        !sweepOn && <AllDone title="Nothing to review" />
      ) : (
        stories.filter((g) => all || g.from < FIRST_ROWS).map((g) => {
          const mine = g.items.filter((i) => i.guess !== null).length;
          return (
            <section key={g.id} aria-labelledby={`notes-fic-${g.id}`} className="mt-8 first:mt-6">
              <div data-flip className={ficId === undefined ? 'flex flex-wrap items-center justify-between gap-x-4 gap-y-1' : 'sr-only'}>
                <h2 id={`notes-fic-${g.id}`} className="min-w-0 text-xl font-semibold tracking-tight lg:text-2xl">
                  {g.title} <span className="count-pop text-sm font-normal tabular-nums tracking-normal text-mossLight" key={g.items.length}>{formatNumber(g.items.length)}</span>
                </h2>
                {stories.length > 1 && mine > 1 && (
                  <button type="button" disabled={busy || sweepOn} onClick={() => setAcceptFor(g.id)} className={btnLinkText}>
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
                      picked={picked.has(keyOf(item))}
                      actions={actions}
                    />
                  );
                })}
              </ol>
            </section>
          );
        })
      )}

      <PickBar
        count={active ? chosen.length : 0}
        actions={[
          { label: 'Cut', run: () => answerPicked('cut') },
          { label: 'Keep', run: () => answerPicked('keep') },
        ]}
        onClear={clear}
      />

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

// Typos are shown in this many rows per section, then "Show more".
const TYPO_PAGE = 50;

// A text deleted in the reader, which can be long: its start is enough to know it by.
function DeletedText({ text }: { text: string }) {
  return (
    <>
      <span className="mb-1 block text-sm text-muted">Deleted {plural(text.split(/\s+/).filter(Boolean).length, 'word', 'words')}</span>
      <del className="line-clamp-4 whitespace-pre-line decoration-warnLight">{text}</del>
    </>
  );
}

// An edit is kept as its whole sentence. Only the words that changed are scratched out; the rest is there to read.
function EditText({ old, next }: { old: string; next: string }) {
  const parts = useMemo(() => wordDiff(old, next), [old, next]);
  return (
    <>
      {parts.map((p, i) => (
        <Fragment key={i}>
          {i > 0 && ' '}
          {p.old === p.new ? p.old : <Scratch old={p.old} next={p.new} />}
        </Fragment>
      ))}
    </>
  );
}

// The line a fix is in, as the story says it now and as the app would have it. A line break ends it.
function linesOf(item: FixItem): { now: string; suggested: string } {
  const before = item.before.slice(item.before.lastIndexOf('\n') + 1);
  const cut = item.after.indexOf('\n');
  const after = cut < 0 ? item.after : item.after.slice(0, cut);
  const line = (word: string) => `${before}${word}${after}`.trim();
  return { now: line(item.state === 'fixed' ? item.new : item.old), suggested: line(item.new) };
}

// The line of a fix, to be put in the person's own words. It starts from the app's version. Enter saves, Escape leaves.
function OwnWords({ start, now, onSave, onCancel }: { start: string; now: string; onSave: (text: string, from: HTMLElement) => void; onCancel: () => void }) {
  const [text, setText] = useState(start);
  const area = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${el.scrollHeight + 2}px`;
  }, [text]);
  useEffect(() => area.current?.focus(), []);
  const line = text.replace(/\s+/g, ' ').trim();
  const ready = line !== '' && line !== now;
  return (
    <>
      <textarea
        ref={area}
        aria-label="The line in your words"
        rows={1}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
            e.preventDefault();
            if (ready) onSave(line, e.currentTarget);
          } else if (e.key === 'Escape') {
            e.stopPropagation();
            onCancel();
          }
        }}
        className="block w-full resize-none overflow-hidden rounded-lg border border-fieldEdge bg-field px-3 py-2 text-base text-text focus:border-moss focus:outline-none"
      />
      <div className="mt-3 flex flex-wrap gap-2">
        <button type="button" className={btnGuess} disabled={!ready} onClick={(e) => onSave(line, e.currentTarget)}>
          Save
        </button>
        <button type="button" className={btnSecondary} onClick={onCancel}>
          Cancel
        </button>
      </div>
    </>
  );
}

// The words put into Canadian spelling: one line per fic, and one Undo for all of its words.
function Respelt({
  items,
  one,
  onAnswer,
}: {
  items: FixItem[];
  one: boolean;
  onAnswer: (refs: FixRef[], apply: boolean, text: string, from?: HTMLElement) => void;
}) {
  const [shown, setShown] = useState(TYPO_PAGE);
  const ref = (i: FixItem) => ({ fic_id: i.fic_id, key: i.key });
  const rows = (
    <ul className={`flex flex-col gap-3 ${one ? 'mt-6' : 'mt-3'}`}>
      {items.slice(0, shown).map((i) => (
        <li key={i.fic_id} data-flip className="long-row flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-line bg-surface p-4">
          <p className="min-w-0 text-base text-text">
            {!one && <span className="block break-words font-medium">{i.fic_title}</span>}
            <span className={one ? '' : 'text-sm text-muted'}>{plural(i.places, 'word', 'words')} to Canadian spelling</span>
          </p>
          <div className="flex gap-2">
            <button type="button" className={btnGuess} onClick={(e) => onAnswer([ref(i)], true, 'Kept.', e.currentTarget)}>
              Keep it
            </button>
            <button type="button" className={btnSecondary} onClick={(e) => onAnswer([ref(i)], false, 'Back to the American spelling.', e.currentTarget)}>
              Undo
            </button>
          </div>
        </li>
      ))}
    </ul>
  );
  if (one) return rows;
  return (
    <>
      <Fold label="Canadian spelling, by fic" count={items.length} className="mt-3">
        {rows}
        {items.length > shown && (
          <button type="button" onClick={() => setShown((n) => n + TYPO_PAGE)} className={`${btnLinkText} mt-3`}>
            Show more
          </button>
        )}
      </Fold>
      <button type="button" data-flip className={`${btnLinkText} mt-3`} onClick={() => onAnswer(items.map(ref), true, 'Marked as fine.')}>
        Keep the spelling in all of them
      </button>
    </>
  );
}

// What the line above the list says after an answer. `also` is what Undo has to take back besides the answer.
interface Said {
  text: string;
  also?: () => Promise<void>;
}

// The Typos list (spec-typos.md): unsure fixes to answer, fixes the app made by itself, and the person's own edits.
function TyposReview({ active, ficId, onLeft }: { active: boolean; ficId: number | undefined; onLeft: OnLeft }) {
  const [items, setItems] = useState<FixItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [last, setLast] = useState<Said | null>(null);
  // The row whose line is open to be put in the person's own words, and what was typed if a save did not work.
  const [open, setOpen] = useState<string | null>(null);
  const drafts = useRef(new Map<string, string>());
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

  const left = items?.filter((i) => i.kind !== 'mine' && i.kind !== 'canadian' && i.state === 'unsure' && !i.answered).length;
  useEffect(() => {
    if (left !== undefined) onLeft('typos', left);
  }, [left, onLeft]);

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
    said: Said | null,
    others: HTMLElement[] = [],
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
    leave(
      from?.closest('li') ?? null,
      side,
      () => {
        setError(null);
        setLast(said);
        setItems((prev) => prev && prev.filter((i) => !gone.has(fixKey(i))));
      },
      null,
      others,
    );
  };

  const undo = async () => {
    setLast(null);
    let failure: string | null = null;
    try {
      if (!takeBack()) {
        await allSaved();
        await last?.also?.();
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

  const saveOwn = (item: FixItem, text: string, from: HTMLElement) => {
    const { now } = linesOf(item);
    let edit: string | null = null;
    drafts.current.set(fixKey(item), text);
    setOpen(null);
    takeOff(
      [item],
      async () => {
        edit = await api.fixEdit(item.fic_id, item.key, now, text);
        drafts.current.delete(fixKey(item));
      },
      'That line could not be changed. Try again.',
      from,
      'right',
      { text: 'Changed to your words.', also: async () => void (edit !== null && (await api.editRemove(item.fic_id, edit))) },
    );
  };
  // The line of a row, open to be edited.
  const ownWords = (item: FixItem) => {
    const { now, suggested } = linesOf(item);
    return (
      <OwnWords
        start={drafts.current.get(fixKey(item)) ?? suggested}
        now={now}
        onSave={(text, from) => saveOwn(item, text, from)}
        onCancel={() => setOpen(null)}
      />
    );
  };
  const editButton = (item: FixItem) => (
    <button type="button" className={btnSecondary} onClick={() => setOpen(fixKey(item))}>
      Edit
    </button>
  );

  const groups = useMemo(() => {
    const byFic = new Map<number, { title: string; unsure: FixItem[]; fixed: FixItem[]; edits: FixItem[] }>();
    for (const item of items ?? []) {
      if (item.kind === 'canadian') continue;
      let g = byFic.get(item.fic_id);
      if (!g) {
        g = { title: item.fic_title, unsure: [], fixed: [], edits: [] };
        byFic.set(item.fic_id, g);
      }
      // Answered fixes and undone sure fixes are not listed here.
      if (item.kind === 'mine') {
        if (!item.answered) g.edits.push(item);
      }
      else if (item.state === 'unsure' && !item.answered) g.unsure.push(item);
      else if (item.sure && item.state === 'fixed' && !item.answered) g.fixed.push(item);
    }
    return [...byFic.entries()].map(([id, g]) => ({ id, ...g })).filter((g) => g.unsure.length + g.fixed.length + g.edits.length > 0);
  }, [items]);

  const respelt = useMemo(() => (items ?? []).filter((i) => i.kind === 'canadian' && i.state === 'fixed' && !i.answered), [items]);

  const { picked, pick, clear } = usePicks(() => groups.flatMap((g) => g.unsure.slice(0, limitOf(`${g.id}:unsure`)).map(fixKey)));
  const chosen = useMemo(() => groups.flatMap((g) => g.unsure).filter((i) => picked.has(fixKey(i))), [groups, picked]);
  const list = useRef<HTMLDivElement>(null);
  const answerPicked = (apply: boolean) => {
    const refs = chosen.filter((i) => !isSaving(fixKey(i))).map((i) => ({ fic_id: i.fic_id, key: i.key }));
    if (refs.length === 0) return;
    const [first, ...others] = onScreen([...(list.current?.querySelectorAll<HTMLLIElement>('li[data-picked]') ?? [])]);
    const said = { text: `${apply ? 'Changed' : 'Left'} ${plural(refs.length, 'word', 'words')}.` };
    clear();
    takeOff(refs, () => api.fixesAnswer(refs, apply), 'Those answers could not be saved. Try again.', first, apply ? 'right' : 'left', said, others);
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
  if (items === null) return <Loading label="Loading the typos" />;

  const limitOf = (key: string) => limits[key] ?? TYPO_PAGE;
  const showMore = (key: string) => setLimits((prev) => ({ ...prev, [key]: limitOf(key) + TYPO_PAGE }));

  return (
    <div ref={list} className="mt-6">
      {last && (
        <p role="status" className="mt-4 text-base text-text">
          {last.text}{' '}
          <button type="button" onClick={() => void undo()} className={btnLinkText}>
            Undo
          </button>
        </p>
      )}
      {error && <Notice className="mt-4">{error}</Notice>}

      {respelt.length > 0 && <Respelt items={respelt} one={ficId !== undefined} onAnswer={answerFixes} />}

      {groups.length === 0 ? (
        respelt.length === 0 && <AllDone title="No typos to look at." />
      ) : (
        groups.map((g) => {
          const unsureKey = `${g.id}:unsure`;
          const fixedKey = `${g.id}:fixed`;
          const editKey = `${g.id}:edits`;
          return (
            <section key={g.id} aria-labelledby={`typos-fic-${g.id}`} className="mt-8 first:mt-6">
              <h2 id={`typos-fic-${g.id}`} data-flip className={ficId === undefined ? 'text-xl font-semibold tracking-tight lg:text-2xl' : 'sr-only'}>
                {g.title}
              </h2>

              {g.unsure.length > 0 && (
                <div className="mt-4">
                  <h3 data-flip className="text-sm font-medium uppercase tracking-wider text-muted">Not sure</h3>
                  <ul className="mt-3 flex flex-col gap-3">
                    {g.unsure.slice(0, limitOf(unsureKey)).map((item) => (
                      <li
                        key={item.key}
                        data-flip
                        data-picked={picked.has(fixKey(item)) || undefined}
                        {...rowPick((run) => pick(fixKey(item), run))}
                        className={`long-row relative cursor-pointer rounded-2xl border border-line ${pickedCls(picked.has(fixKey(item)))} p-4`}
                      >
                        <PickBox label={`Select ${item.old}`} picked={picked.has(fixKey(item))} onPick={(run) => pick(fixKey(item), run)} />
                        {open === fixKey(item) ? (
                          <div className="pr-10">{ownWords(item)}</div>
                        ) : (
                          <>
                        <p className="pr-10 text-base text-text">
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
                          {editButton(item)}
                        </div>
                          </>
                        )}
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
                        {open === fixKey(item) ? (
                          ownWords(item)
                        ) : (
                          <>
                        <p className="text-base text-text">
                          {item.before}
                          <Scratch old={item.old} next={item.new} />
                          {item.after}
                        </p>
                        <div className="mt-3 flex flex-wrap gap-2">
                          <button
                            type="button"
                            className={btnGuess}
                            onClick={(e) => answerFixes([{ fic_id: item.fic_id, key: item.key }], true, 'Kept.', e.currentTarget)}
                          >
                            Keep it
                          </button>
                          <button
                            type="button"
                            className={btnSecondary}
                            onClick={(e) => answerFixes([{ fic_id: item.fic_id, key: item.key }], false, 'Put back.', e.currentTarget)}
                          >
                            Undo
                          </button>
                          {editButton(item)}
                        </div>
                          </>
                        )}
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
                      <li key={item.key} data-flip className="long-row rounded-2xl border border-line bg-surface p-4">
                        <p className="text-base text-text">
                          {item.new === '' ? <DeletedText text={item.old} /> : <EditText old={item.old} next={item.new} />}
                          {item.places > 1 && <span className="text-sm text-muted"> · {plural(item.places, 'place', 'places')}</span>}
                        </p>
                        <div className="mt-3 flex flex-wrap gap-2">
                          <button
                            type="button"
                            className={btnGuess}
                            onClick={(e) => answerFixes([{ fic_id: item.fic_id, key: item.key }], true, 'Kept.', e.currentTarget)}
                          >
                            Keep it
                          </button>
                          <button type="button" className={btnSecondary} onClick={(e) => removeEdit(item, e.currentTarget)}>
                            Undo
                          </button>
                        </div>
                      </li>
                    ))}
                  </ul>
                  {g.edits.length > limitOf(editKey) && (
                    <button type="button" onClick={() => showMore(editKey)} className={`${btnLinkText} mt-3`}>
                      Show more
                    </button>
                  )}
                  {g.edits.length > 1 && (
                    <button
                      type="button"
                      data-flip
                      className={`${btnLinkText} mt-3 block`}
                      onClick={() => answerFixes(g.edits.map((i) => ({ fic_id: i.fic_id, key: i.key })), true, 'Your edits are kept.')}
                    >
                      Keep all my edits
                    </button>
                  )}
                </div>
              )}
            </section>
          );
        })
      )}
      <PickBar
        count={active ? chosen.length : 0}
        actions={[
          { label: 'Change', run: () => answerPicked(true) },
          { label: 'Leave it', run: () => answerPicked(false) },
        ]}
        onClear={clear}
      />
    </div>
  );
}
