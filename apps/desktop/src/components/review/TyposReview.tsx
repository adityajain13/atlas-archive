import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api } from '../../api';
import type { FixItem, FixRef } from '../../api/types';
import { errorText } from '../../lib/errors';
import { plural } from '../../lib/format';
import { leave, type Side } from '../../lib/motion';
import { allSaved, isSaving, keepRows, readList, save, takeBack } from '../../lib/saveQueue';
import { usePicks } from '../../lib/usePicks';
import { useSweep } from '../../lib/useSweep';
import { useLibrary } from '../../state/LibraryContext';
import { AllDone } from '../AllDone';
import { Fold } from '../Fold';
import { Loading } from '../Loading';
import { Notice } from '../Notice';
import { PickBar } from '../PickBar';
import { btnGuess, btnLinkText, btnSecondary } from '../ui';
import { FixRow, linesOf, OwnWords } from './FixRow';
import { fixKey, refOf, Said, Unread, useReload, type ListProps } from './shared';

// Rows are shown this many at a time in each part of the list, then "Show more".
const PAGE = 50;
const HEADING = 'text-sm font-medium uppercase tracking-wider text-muted';

// What the line above the list says after an answer. `also` is what Undo has to take back besides the answer.
interface LastAnswer {
  text: string;
  also?: () => Promise<void>;
}

// One answer to one row, or to several. `from` is the button that was pressed.
type Answer = (item: FixRef, apply: boolean, text: string, from: HTMLElement) => void;
type AnswerMany = (items: FixRef[], apply: boolean, text: string, from?: HTMLElement) => void;

interface Group {
  id: number;
  title: string;
  unsure: FixItem[];
  fixed: FixItem[];
  edits: FixItem[];
}

// What still waits to be seen, by fic: fixes to answer, fixes the app made by itself, and the person's own edits.
function groupsOf(items: FixItem[]): Group[] {
  const byFic = new Map<number, Group>();
  for (const item of items) {
    if (item.answered || item.kind === 'canadian') continue;
    const part = item.kind === 'mine' ? 'edits' : item.state === 'unsure' ? 'unsure' : item.sure && item.state === 'fixed' ? 'fixed' : null;
    if (!part) continue;
    const g = byFic.get(item.fic_id) ?? { id: item.fic_id, title: item.fic_title, unsure: [], fixed: [], edits: [] };
    byFic.set(item.fic_id, g);
    g[part].push(item);
  }
  return [...byFic.values()];
}

// The closed fold before a button that answers what is in it.
function closedFold(button?: HTMLElement): HTMLElement | null {
  const fold = button?.previousElementSibling;
  return fold instanceof HTMLDetailsElement && !fold.open ? fold : null;
}

// Rows with a "Show more" under them.
function Rows({ items, row, className = 'mt-3' }: { items: FixItem[]; row: (item: FixItem) => ReactNode; className?: string }) {
  const [shown, setShown] = useState(PAGE);
  return (
    <>
      <ul className={`flex flex-col gap-3 ${className}`}>{items.slice(0, shown).map(row)}</ul>
      {items.length > shown && (
        <button type="button" onClick={() => setShown((n) => n + PAGE)} className={`${btnLinkText} mt-3`}>
          Show more
        </button>
      )}
    </>
  );
}

// The words put into Canadian spelling: one line per fic, and one Undo for all of its words.
function Respelt({ items, one, answer, answerMany }: { items: FixItem[]; one: boolean; answer: Answer; answerMany: AnswerMany }) {
  const row = (i: FixItem) => (
    <li key={i.fic_id} data-flip data-key={fixKey(i)} className="long-row flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-line bg-surface p-4">
      <p className="min-w-0 text-base text-text">
        {!one && <span className="block break-words font-medium">{i.fic_title}</span>}
        <span className={one ? '' : 'text-sm text-muted'}>{plural(i.places, 'word', 'words')} to Canadian spelling</span>
      </p>
      <div className="flex gap-2">
        <button type="button" className={btnGuess} onClick={(e) => answer(i, true, 'Kept.', e.currentTarget)}>
          Keep it
        </button>
        <button type="button" className={btnSecondary} onClick={(e) => answer(i, false, 'Back to the American spelling.', e.currentTarget)}>
          Undo
        </button>
      </div>
    </li>
  );
  if (one) return <Rows items={items} row={row} className="mt-6" />;
  return (
    <>
      <Fold label="Canadian spelling, by fic" count={items.length} className="mt-3">
        <Rows items={items} row={row} />
      </Fold>
      <button type="button" data-flip className={`${btnLinkText} mt-3`} onClick={(e) => answerMany(items, true, 'Marked as fine.', e.currentTarget)}>
        Keep the spelling in all of them
      </button>
    </>
  );
}

// The Typos list: unsure fixes to answer, fixes the app made by itself, and the person's own edits.
export function TyposReview({ active, ficId, onLeft }: ListProps) {
  const [items, setItems] = useState<FixItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [last, setLast] = useState<LastAnswer | null>(null);
  // The row whose line is open to be put in the person's own words, and what was typed if a save did not work.
  const [open, setOpen] = useState<string | null>(null);
  const drafts = useRef(new Map<string, string>());
  const list = useRef<HTMLDivElement>(null);

  const drop = (keys: ReadonlySet<string>) => setItems((prev) => prev && prev.filter((i) => !keys.has(fixKey(i))));
  const sweeper = useSweep({
    rows: () => new Map([...(list.current?.querySelectorAll<HTMLElement>('li[data-key]') ?? [])].map((el) => [el.dataset.key ?? '', el])),
    drop,
    read: () => load(),
  });
  const { holds } = sweeper;

  const load = useCallback(async () => {
    try {
      const now = await readList(() => api.fixesList(ficId), fixKey);
      if (holds()) return;
      setItems((before) => keepRows(before, now, fixKey));
      setError(null);
    } catch (e) {
      setError(errorText(e, 'The typos could not be read. Try again.'));
    }
  }, [ficId, holds]);

  const { typosCount } = useLibrary();
  useReload(load, typosCount);

  const groups = useMemo(() => groupsOf(items ?? []), [items]);
  const respelt = useMemo(() => (items ?? []).filter((i) => i.kind === 'canadian' && i.state === 'fixed' && !i.answered), [items]);

  const ready = items !== null;
  const left = groups.reduce((n, g) => n + g.unsure.length, 0);
  useEffect(() => {
    if (ready && !sweeper.on) onLeft('typos', left);
  }, [ready, left, onLeft, sweeper.on]);

  // The lists of the other groups can change with an answer, so they are read again when the last one is saved.
  const reading = useRef<ReturnType<typeof setTimeout>>();
  useEffect(() => () => clearTimeout(reading.current), []);

  // Answered rows leave the list at once. If the backend refuses, the list is read again, which puts them back. The
  // message is shown after that read, which would otherwise clear it.
  const saveBehind = (keys: string[], run: () => Promise<unknown>, problem: string) =>
    save({ keys, run }).then(
      () => {
        clearTimeout(reading.current);
        reading.current = setTimeout(() => void load(), 500);
      },
      async (e) => {
        sweeper.stop();
        await load();
        setLast(null);
        setError(errorText(e, problem));
      },
    );

  const takeOff = (item: FixRef, run: () => Promise<unknown>, problem: string, from: HTMLElement, side: Side, said: LastAnswer | null) => {
    const key = fixKey(item);
    if (isSaving(key)) return;
    void saveBehind([key], run, problem);
    leave(from.closest('li'), side, () => {
      setError(null);
      setLast(said);
      drop(new Set([key]));
    });
  };

  const answer: Answer = (item, apply, text, from) =>
    takeOff(item, () => api.fixesAnswer([refOf(item)], apply), 'That answer could not be saved. Try again.', from, apply ? 'right' : 'left', { text });

  // One save and one Undo for all of them, and they leave one after the other.
  const answerMany: AnswerMany = (all, apply, text, from) => {
    const refs = all.filter((i) => !isSaving(fixKey(i))).map(refOf);
    if (refs.length === 0) return;
    void saveBehind(refs.map(fixKey), () => api.fixesAnswer(refs, apply), 'Those answers could not be saved. Try again.');
    void sweeper.run(
      refs.map((i) => ({ key: fixKey(i), side: apply ? 'right' : 'left' })),
      () => {
        setError(null);
        setLast({ text });
        clear();
      },
      closedFold(from),
    );
  };

  const undo = async () => {
    sweeper.stop();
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
    takeOff(item, () => api.editRemove(item.fic_id, item.key), 'That edit could not be removed. Try again.', from, 'left', null);

  const saveOwn = (item: FixItem, text: string, from: HTMLElement) => {
    const { now } = linesOf(item);
    let edit: string | null = null;
    drafts.current.set(fixKey(item), text);
    setOpen(null);
    takeOff(
      item,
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
  // What lets a row be put in the person's own words.
  const editing = (item: FixItem) => {
    const { now, suggested } = linesOf(item);
    return {
      onEdit: () => setOpen(fixKey(item)),
      editor: open === fixKey(item) && (
        <OwnWords
          start={drafts.current.get(fixKey(item)) ?? suggested}
          now={now}
          onSave={(text, from) => saveOwn(item, text, from)}
          onCancel={() => setOpen(null)}
        />
      ),
    };
  };

  // Shift picks a run of the rows that are drawn.
  const { picked, pick, clear } = usePicks(() => {
    const unsure = new Set(groups.flatMap((g) => g.unsure).map(fixKey));
    return [...(list.current?.querySelectorAll<HTMLElement>('li[data-key]') ?? [])].map((el) => el.dataset.key ?? '').filter((k) => unsure.has(k));
  });
  const chosen = useMemo(() => groups.flatMap((g) => g.unsure).filter((i) => picked.has(fixKey(i))), [groups, picked]);
  const answerPicked = (apply: boolean) => {
    answerMany(chosen, apply, `${apply ? 'Changed' : 'Left'} ${plural(chosen.length, 'word', 'words')}.`);
  };

  if (error && items === null) return <Unread problem={error} onRetry={() => void load()} />;
  if (items === null) return <Loading label="Loading the typos" />;

  const unsureRow = (item: FixItem) => (
    <FixRow
      key={item.key}
      item={item}
      yes={{ label: 'Change', run: (from) => answer(item, true, 'Changed.', from) }}
      no={{ label: 'Leave it', run: (from) => answer(item, false, 'Left as it was.', from) }}
      pick={{ picked: picked.has(fixKey(item)), onPick: (run) => pick(fixKey(item), run) }}
      {...editing(item)}
    />
  );
  const fixedRow = (item: FixItem) => (
    <FixRow
      key={item.key}
      item={item}
      yes={{ label: 'Keep it', run: (from) => answer(item, true, 'Kept.', from) }}
      no={{ label: 'Undo', run: (from) => answer(item, false, 'Put back.', from) }}
      {...editing(item)}
    />
  );
  const editRow = (item: FixItem) => (
    <FixRow
      key={item.key}
      item={item}
      yes={{ label: 'Keep it', run: (from) => answer(item, true, 'Kept.', from) }}
      no={{ label: 'Undo', run: (from) => removeEdit(item, from) }}
    />
  );

  return (
    <div ref={list} className="mt-6">
      {last && <Said text={last.text} onUndo={() => void undo()} className="mt-4 text-base" />}
      {error && <Notice className="mt-4">{error}</Notice>}

      {respelt.length > 0 && <Respelt items={respelt} one={ficId !== undefined} answer={answer} answerMany={answerMany} />}

      {/* After the last of the answered ones has left the screen. */}
      {groups.length === 0 && respelt.length === 0 && !sweeper.on && <AllDone title="No typos to look at." />}
      {groups.map((g) => (
        <section key={g.id} aria-labelledby={`typos-fic-${g.id}`} className="mt-8 first:mt-6">
          <h2 id={`typos-fic-${g.id}`} data-flip className={ficId === undefined ? 'text-xl font-semibold tracking-tight lg:text-2xl' : 'sr-only'}>
            {g.title}
          </h2>

          {g.unsure.length > 0 && (
            <div className="mt-4">
              <h3 data-flip className={HEADING}>
                Not sure
              </h3>
              <Rows items={g.unsure} row={unsureRow} />
            </div>
          )}

          {g.fixed.length > 0 && (
            <div>
              <Fold label="Fixed by itself" count={g.fixed.length} className="mt-6">
                <Rows items={g.fixed} row={fixedRow} />
              </Fold>
              <button type="button" data-flip className={`${btnLinkText} mt-3`} onClick={(e) => answerMany(g.fixed, true, 'Marked as fine.', e.currentTarget)}>
                These are fine
              </button>
            </div>
          )}

          {g.edits.length > 0 && (
            <div className="mt-6">
              <h3 data-flip className={HEADING}>
                Your edits
              </h3>
              <Rows items={g.edits} row={editRow} />
              {g.edits.length > 1 && (
                <button type="button" data-flip className={`${btnLinkText} mt-3 block`} onClick={() => answerMany(g.edits, true, 'Your edits are kept.')}>
                  Keep all my edits
                </button>
              )}
            </div>
          )}
        </section>
      ))}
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
