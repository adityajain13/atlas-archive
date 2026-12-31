import { startTransition, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { api } from '../../api';
import type { Decision, PassageItem } from '../../api/types';
import { errorText } from '../../lib/errors';
import { formatNumber, plural } from '../../lib/format';
import { isTyping } from '../../lib/labels';
import { glideTo, leave } from '../../lib/motion';
import { allSaved, isSaving, keepRows, readList, save, takeBack } from '../../lib/saveQueue';
import { usePicks } from '../../lib/usePicks';
import { useSweep } from '../../lib/useSweep';
import { useLibrary } from '../../state/LibraryContext';
import { AllDone } from '../AllDone';
import { ConfirmDialog } from '../ConfirmDialog';
import { Loading } from '../Loading';
import { Notice } from '../Notice';
import { PickBar } from '../PickBar';
import { Spinner } from '../Spinner';
import { btnLinkText, btnPrimary } from '../ui';
import { NoteRow, type RowActions } from './NoteRow';
import { noteKey, Said, Unread, useReload, type ListProps } from './shared';

const FIRST_ROWS = 12;
const DONE: Record<Decision, string> = { cut: 'Cut', keep: 'Kept' };
const excerpt = (text: string) => (text.length > 60 ? `${text.slice(0, 60).trim()}…` : text);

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

// How far down the bars reach when the page is scrolled: the app's, and the tabs that stop under it.
function stuckHeight(): number {
  const tabs = document.querySelector<HTMLElement>('[data-review-tabs]');
  return tabs ? (parseFloat(getComputedStyle(tabs).top) || 0) + tabs.offsetHeight : 0;
}

function isInDialog(): boolean {
  return document.querySelector('[role="dialog"], [role="alertdialog"]') !== null;
}

// The notes to review: keyboard first (up and down move, C cuts, K keeps, Z undoes), with the mouse working too. Its
// keys work only while its tab is the one shown.
export function NotesReview({ active, ficId, onLeft }: ListProps) {
  const { reviewCount } = useLibrary();
  const [items, setItems] = useState<PassageItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [focusIdx, setFocusIdx] = useState(0);
  const [last, setLast] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  // Whose guesses are being accepted: every story's, or one's.
  const [acceptFor, setAcceptFor] = useState<number | 'all' | null>(null);
  const [busy, setBusy] = useState(false);
  const busyRef = useRef(false);
  const activeRef = useRef(active);
  activeRef.current = active;
  // The row of the last answer, when it was one row: an Undo goes to it.
  const lastRow = useRef<string | null>(null);
  const wantFocus = useRef<false | 'show' | 'still'>(false);
  // Goes up with each wish for focus, as the place in the list can be the same as before.
  const [focusAsk, setFocusAsk] = useState(0);
  const rows = useRef(new Map<string, HTMLLIElement>());
  // The first rows are drawn at once and the rest right after, so that a long list opens without a wait.
  const [all, setAll] = useState(false);

  const itemsRef = useRef(items);
  itemsRef.current = items;
  const setList = (next: PassageItem[]) => {
    itemsRef.current = next;
    setItems(next);
  };
  const sweeper = useSweep({
    rows: () => rows.current,
    drop: (keys) => setList((itemsRef.current ?? []).filter((x) => !keys.has(noteKey(x)))),
    read: () => load(),
  });
  const { holds } = sweeper;

  const load = useCallback(async () => {
    try {
      const list = byStory(await readList(() => api.listReview(ficId), noteKey));
      if (holds()) return null;
      setItems((before) => keepRows(before, list, noteKey));
      setError(null);
      return list;
    } catch (e) {
      setError(errorText(e, 'The review list could not be read. Try again.'));
      return null;
    }
  }, [ficId, holds]);

  useReload(load, reviewCount);

  const left = items?.length;
  useEffect(() => {
    if (left !== undefined && !sweeper.on) onLeft('notes', left);
  }, [left, onLeft, sweeper.on]);

  const ready = items !== null;
  useEffect(() => {
    if (ready) startTransition(() => setAll(true));
  }, [ready]);

  // Moves focus only when the person moves it with a key or an answer, so the page does not jump on load.
  useEffect(() => {
    if (!wantFocus.current || !items) return;
    const item = items[focusIdx];
    // An answered row's place is taken by the next one, which is where the person looks already.
    const row = item && rows.current.get(noteKey(item));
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

  // A refused answer: its rows are on the list again after this read, and the message comes after it.
  const refused = (problem: string) => async (e: unknown) => {
    sweeper.stop();
    await load();
    setLast(null);
    setError(errorText(e, problem));
  };

  const answer = (key: string, decision: Decision) => {
    const now = itemsRef.current ?? [];
    const at = now.findIndex((x) => noteKey(x) === key);
    const item = now[at];
    if (!item || busyRef.current || isSaving(noteKey(item))) return;
    const pick = { fic_id: item.fic_id, id: item.id, decision };
    save({
      keys: [noteKey(item)],
      run: () => api.answer([{ fic_id: item.fic_id, id: item.id }], decision),
      together: { kind: 'notes', value: pick, run: (picks: (typeof pick)[]) => api.answerEach(picks) },
    }).catch(refused('That answer could not be saved. Try again.'));
    const row = rows.current.get(key) ?? null;
    const next = now.filter((x) => x !== item);
    leave(
      row,
      decision === 'cut' ? 'left' : 'right',
      () => {
        setList(next);
        setError(null);
        lastRow.current = key;
        setLast(`${DONE[decision]} “${excerpt(item.text)}”`);
        // Focus goes to the next item, which takes this one's place. The page does not jump.
        focusTo(at, next.length, 'still');
        if (next.length === 0) wantFocus.current = false;
      },
      decision === 'cut' ? row?.querySelector('[data-note]') : null,
    );
  };

  const { picked, pick, clear } = usePicks(() => (itemsRef.current ?? []).map(noteKey));
  const chosen = useMemo(() => (items ?? []).filter((i) => picked.has(noteKey(i))), [items, picked]);

  // Several rows get their answers in one save, which one Undo takes back, and leave one after the other.
  const answerMany = async (mine: PassageItem[], decisionOf: (item: PassageItem) => Decision, run: () => Promise<unknown>, said: string, problem: string) => {
    const at = (itemsRef.current ?? []).indexOf(mine[0]);
    save({ keys: mine.map(noteKey), run }).catch(refused(problem));
    lastRow.current = null;
    const swept = await sweeper.run(
      mine.map((x) => {
        const cut = decisionOf(x) === 'cut';
        return { key: noteKey(x), side: cut ? 'left' : 'right', strike: cut };
      }),
      () => {
        setError(null);
        setLast(said);
        clear();
      },
    );
    const count = itemsRef.current?.length ?? 0;
    // The keyboard goes on from there, unless the person went to another tab.
    if (swept && count > 0 && activeRef.current) focusTo(at, count, 'still');
  };

  const answerPicked = (decision: Decision) => {
    const mine = (itemsRef.current ?? []).filter((x) => picked.has(noteKey(x)) && !isSaving(noteKey(x)));
    if (mine.length === 0 || busyRef.current) return;
    if (mine.length === 1) {
      clear();
      answer(noteKey(mine[0]), decision);
      return;
    }
    void answerMany(
      mine,
      () => decision,
      () => api.answer(mine.map((x) => ({ fic_id: x.fic_id, id: x.id })), decision),
      `${DONE[decision]} ${plural(mine.length, 'part', 'parts')}.`,
      'Those answers could not be saved. Try again.',
    );
  };

  const undo = async () => {
    if (busyRef.current || !last) return;
    sweeper.stop();
    const back = lastRow.current;
    busyRef.current = true;
    setBusy(true);
    try {
      // An answer still waiting to be saved is only taken off the queue.
      let undone = takeBack();
      if (!undone) {
        await allSaved();
        undone = await api.undoLastAnswer();
      }
      if (undone) {
        const list = await load();
        if (list && back) {
          const at = list.findIndex((x) => noteKey(x) === back);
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
  useLayoutEffect(() => {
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
          else if (items[focusIdx]) answer(noteKey(items[focusIdx]), 'cut');
          break;
        case 'k':
        case 'K':
          if (chosen.length > 0) answerPicked('keep');
          else if (items[focusIdx]) answer(noteKey(items[focusIdx]), 'keep');
          break;
        case 'x':
        case 'X':
          if (items[focusIdx]) pick(noteKey(items[focusIdx]), e.shiftKey);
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
      focus: (key) => setFocusIdx(Math.max(0, (itemsRef.current ?? []).findIndex((x) => noteKey(x) === key))),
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
    if (busyRef.current || mine.length === 0) return;
    // The dialog is gone from the screen before the first row goes.
    await new Promise((r) => setTimeout(r, 60));
    await answerMany(
      mine,
      (x) => x.guess ?? 'keep',
      () => api.acceptGuesses(mine.map((x) => ({ fic_id: x.fic_id, id: x.id }))),
      `Accepted ${plural(mine.length, 'guess', 'guesses')}.`,
      'The guesses could not be accepted. Try again.',
    );
  };

  if (error && items === null) return <Unread problem={error} onRetry={() => void load()} />;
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
          <button type="button" disabled={busy || sweeper.on} onClick={() => setAcceptFor('all')} className={`${btnPrimary} gap-2`}>
            {busy && <Spinner />}
            {guessed.length === 1 ? 'Accept the guess' : `Accept all ${formatNumber(guessed.length)} guesses`}
          </button>
        )}
      </header>

      <div className="mt-4 flex flex-wrap items-center gap-x-4 gap-y-2 text-sm text-faint lg:text-base">
        {last && <Said text={last} disabled={busy} onUndo={() => void undo()} />}
        {count > 0 && <p className="keyboard-hint">Up and down move. C cuts, K keeps, X selects, Z undoes.</p>}
      </div>

      {error && items && <Notice className="mt-4">{error}</Notice>}

      {count === 0 ? (
        // After the last of the accepted ones has left the screen.
        !sweeper.on && <AllDone title="Nothing to review" />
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
                  <button type="button" disabled={busy || sweeper.on} onClick={() => setAcceptFor(g.id)} className={btnLinkText}>
                    Accept these {formatNumber(mine)} guesses
                  </button>
                )}
              </div>
              <ol className="mt-3 flex flex-col gap-3" aria-label={`Parts to review in ${g.title}`}>
                {(all ? g.items : g.items.slice(0, FIRST_ROWS)).map((item, i) => {
                  const index = g.from + i;
                  return (
                    <NoteRow
                      key={noteKey(item)}
                      item={item}
                      focused={index === focusIdx}
                      expanded={expanded.has(noteKey(item))}
                      picked={picked.has(noteKey(item))}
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
        title={`Accept ${plural(accepting.length, 'guess', 'guesses')}?`}
        message={`This cuts ${plural(guessCuts, 'part', 'parts')} and keeps ${plural(guessKeeps, 'part', 'parts')}. Parts with no guess stay here. You can undo the last answer.`}
        confirmLabel={accepting.length === 1 ? 'Accept it' : `Accept all ${formatNumber(accepting.length)}`}
        busy={busy}
        onConfirm={() => void acceptAll()}
        onCancel={() => setAcceptFor(null)}
      />
    </div>
  );
}
