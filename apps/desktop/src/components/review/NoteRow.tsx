import { memo, useEffect, useId, useRef, useState } from 'react';
import type { Decision, PassageItem } from '../../api/types';
import { sentences } from '../../lib/format';
import { POSITION_LABEL } from '../../lib/labels';
import { rowPick } from '../../lib/usePicks';
import { PickBox, pickedCls } from '../PickBar';
import { btnGuess, btnLinkText, btnSecondary } from '../ui';
import { noteKey } from './shared';

// What a row can do. One object for the life of the list, so that a row is drawn again only when it changed itself.
export interface RowActions {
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
export const NoteRow = memo(function NoteRow({ item, focused, expanded, picked, actions }: ItemProps) {
  const key = noteKey(item);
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
