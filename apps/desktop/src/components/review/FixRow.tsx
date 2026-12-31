import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import type { FixItem } from '../../api/types';
import { plural } from '../../lib/format';
import { rowPick } from '../../lib/usePicks';
import { wordDiff } from '../../lib/wordDiff';
import { PickBox, pickedCls } from '../PickBar';
import { Scratch } from '../Scratch';
import { btnGuess, btnSecondary } from '../ui';
import { fixKey } from './shared';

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
export function linesOf(item: FixItem): { now: string; suggested: string } {
  const before = item.before.slice(item.before.lastIndexOf('\n') + 1);
  const cut = item.after.indexOf('\n');
  const after = cut < 0 ? item.after : item.after.slice(0, cut);
  const line = (word: string) => `${before}${word}${after}`.trim();
  return { now: line(item.state === 'fixed' ? item.new : item.old), suggested: line(item.new) };
}

// The line of a fix, to be put in the person's own words. It starts from the app's version. Enter saves, Escape leaves.
export function OwnWords({ start, now, onSave, onCancel }: { start: string; now: string; onSave: (text: string, from: HTMLElement) => void; onCancel: () => void }) {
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

// The change itself: a word in its line, a whole line of the person's own, or a text they deleted.
function Change({ item }: { item: FixItem }) {
  if (item.kind !== 'mine') {
    return (
      <>
        {item.before}
        <Scratch old={item.old} next={item.new} />
        {item.after}
      </>
    );
  }
  return (
    <>
      {item.new === '' ? <DeletedText text={item.old} /> : <EditText old={item.old} next={item.new} />}
      {item.places > 1 && <span className="text-sm text-muted"> · {plural(item.places, 'place', 'places')}</span>}
    </>
  );
}

interface RowAction {
  label: string;
  // `from` is the button, which stands in the row.
  run: (from: HTMLElement) => void;
}

interface Props {
  item: FixItem;
  // The app's own choice comes first.
  yes: RowAction;
  no: RowAction;
  onEdit?: () => void;
  // The line opened to be put in the person's own words, in place of the change and its buttons.
  editor?: ReactNode;
  // Only a row that waits for an answer can be picked.
  pick?: { picked: boolean; onPick: (run: boolean) => void };
}

// One change to look at, with its two answers.
export function FixRow({ item, yes, no, onEdit, editor, pick }: Props) {
  const room = pick ? 'pr-10' : '';
  return (
    <li
      data-flip
      data-key={fixKey(item)}
      {...(pick ? rowPick(pick.onPick) : {})}
      className={`long-row rounded-2xl border border-line p-4 ${pick ? `relative cursor-pointer ${pickedCls(pick.picked)}` : 'bg-surface'}`}
    >
      {pick && <PickBox label={`Select ${item.old}`} picked={pick.picked} onPick={pick.onPick} />}
      {editor ? (
        <div className={room}>{editor}</div>
      ) : (
        <>
          <p className={`text-base text-text ${room}`}>
            <Change item={item} />
          </p>
          {pick && <p className="sr-only">Change to “{item.new}”?</p>}
          <div className="mt-3 flex flex-wrap gap-2">
            <button type="button" className={btnGuess} onClick={(e) => yes.run(e.currentTarget)}>
              {yes.label}
            </button>
            <button type="button" className={btnSecondary} onClick={(e) => no.run(e.currentTarget)}>
              {no.label}
            </button>
            {onEdit && (
              <button type="button" className={btnSecondary} onClick={onEdit}>
                Edit
              </button>
            )}
          </div>
        </>
      )}
    </li>
  );
}
