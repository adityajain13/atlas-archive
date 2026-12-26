import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { api } from '../api';
import type { Decision, PassageItem } from '../api/types';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { Loading } from '../components/Loading';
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
          {item.before && <p>{item.before}</p>}
          <p className="my-2 rounded bg-mossDeep px-2 py-1 text-text">{item.text}</p>
          {item.after && <p>{item.after}</p>}
          {!item.before && !item.after && <p className="text-sm text-faint">The story text around this part is not stored.</p>}
        </div>
      )}
    </li>
  );
}

function isInDialog(): boolean {
  return document.querySelector('[role="dialog"], [role="alertdialog"]') !== null;
}

// Notes to review: keyboard first (up and down move, C cuts, K keeps, Z undoes), with the mouse working too.
export function Review() {
  const [params, setParams] = useSearchParams();
  const ficParam = params.get('fic');
  const ficId = ficParam && /^\d+$/.test(ficParam) ? Number(ficParam) : undefined;
  const { fics, reviewCount } = useLibrary();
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
  const ficTitle = useMemo(() => fics?.find((f) => f.id === ficId)?.title, [fics, ficId]);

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
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Review</h1>
          <p className="mt-2 text-sm text-muted lg:text-base">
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
