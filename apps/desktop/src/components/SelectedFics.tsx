import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { api } from '../api';
import type { ReadingStatus } from '../api/types';
import { registerBack } from '../lib/backStack';
import { errorText } from '../lib/errors';
import { READING } from '../lib/filters';
import { formatNumber, plural } from '../lib/format';
import { READING_LABEL } from '../lib/labels';
import { useLibrary } from '../state/LibraryContext';
import { ConfirmDialog } from './ConfirmDialog';
import { EditMany } from './EditMany';
import { ShelvesDialog } from './library/ShelvesDialog';
import { btnDangerText, btnSecondary } from './ui';

const SAID_MS = 4000;
const PLACE = 'pointer-events-none fixed inset-x-0 bottom-[calc(3.5rem+env(safe-area-inset-bottom))] z-20 flex justify-center px-3 lg:bottom-6';

interface Props {
  open: boolean;
  selected: ReadonlySet<number>;
  // What stays selected: nothing after a change, or the fics that could not be changed.
  onSelect: (ids: number[]) => void;
  onClose: () => void;
}

// What to do with the selected fics, on the Library and on All fics. It stands at the bottom of the window, over the bar
// of a phone, and afterwards says for a moment what was done.
export function SelectedFics({ open, selected, onSelect, onClose }: Props) {
  const { fics, reload } = useLibrary();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [shelving, setShelving] = useState(false);

  // Escape and the back button of a phone end the selection. A dialog over it takes them first.
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    if (!open) {
      setError(null);
      return;
    }
    setSaid(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !e.defaultPrevented) close.current();
    };
    window.addEventListener('keydown', onKey);
    const off = registerBack(() => close.current());
    return () => {
      window.removeEventListener('keydown', onKey);
      off();
    };
  }, [open]);
  useEffect(() => {
    if (said === null) return;
    const t = setTimeout(() => setSaid(null), SAID_MS);
    return () => clearTimeout(t);
  }, [said]);

  const picked = fics?.filter((f) => selected.has(f.id)) ?? [];
  const live = picked.filter((f) => !f.removed);
  const allRemoved = picked.length > 0 && live.length === 0;
  const none = picked.length === 0;

  const finish = async (changed: number, failed: number[], done: string) => {
    onSelect(failed);
    setError(failed.length > 0 ? `${plural(failed.length, 'fic', 'fics')} could not be changed. Try again.` : null);
    if (changed > 0) setSaid(`${plural(changed, 'fic', 'fics')} ${done}`);
    await reload();
  };

  const setStatus = async (status: ReadingStatus) => {
    const ids = picked.map((f) => f.id);
    setBusy(true);
    setError(null);
    try {
      await api.setReadingStatus(ids, status);
      await finish(ids.length, [], `marked ${READING_LABEL[status].toLowerCase()}.`);
    } catch (e) {
      setError(errorText(e, 'The reading status could not be changed. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  // One by one, so that a fic that fails does not stop the rest.
  const moveAll = async (work: (id: number) => Promise<void>, ids: number[], done: string) => {
    setRemoving(false);
    setBusy(true);
    setError(null);
    const failed: number[] = [];
    for (const id of ids) {
      try {
        await work(id);
      } catch {
        failed.push(id);
      }
    }
    await finish(ids.length - failed.length, failed, done);
    setBusy(false);
  };

  const off = busy || none;
  return (
    <>
      {/* Room under the list, so that its last row can be scrolled clear of the bar. */}
      {open && <div aria-hidden="true" className="h-32 lg:h-20" />}
      {createPortal(
        open ? (
          <div className={PLACE}>
            <div role="region" aria-label="Selected fics" className="pick-bar pointer-events-auto w-full max-w-md rounded-2xl border border-fieldEdge bg-surface p-2 shadow-xl shadow-ink lg:w-auto lg:max-w-none">
              {error && (
                <p role="alert" className="px-2 pb-2 text-sm text-warnLight lg:text-base">
                  {error}
                </p>
              )}
              <div className="flex flex-wrap items-center gap-1 lg:flex-nowrap lg:gap-2">
                <p aria-live="polite" className="mr-auto whitespace-nowrap px-1 text-base lg:px-2 tabular-nums text-text lg:mr-0">
                  {none ? 'Pick fics' : `${formatNumber(picked.length)} selected`}
                </p>
                {/* On a phone the reading statuses have a line of their own, under the rest. */}
                <div role="group" aria-label="Mark" className="order-last mt-1 flex w-full gap-2 lg:mt-0 lg:order-none lg:w-auto">
                  {READING.map((r) => (
                    <button key={r.value} type="button" aria-label={`Mark ${r.label.toLowerCase()}`} disabled={off} onClick={() => void setStatus(r.value)} className={`${btnSecondary} flex-1 whitespace-nowrap lg:flex-none`}>
                      {r.label}
                    </button>
                  ))}
                </div>
                <button type="button" disabled={off} onClick={() => setEditing(true)} className={`${btnSecondary} max-lg:!px-3`}>
                  Edit
                </button>
                {!allRemoved && (
                  <button type="button" disabled={off} onClick={() => setShelving(true)} className={`${btnSecondary} max-lg:!px-3`}>
                    Shelves
                  </button>
                )}
                {allRemoved ? (
                  <button type="button" disabled={off} onClick={() => void moveAll(api.putBackFic, picked.map((f) => f.id), 'put back.')} className={btnSecondary}>
                    Put back
                  </button>
                ) : (
                  <button type="button" disabled={off} onClick={() => setRemoving(true)} className={btnDangerText}>
                    Remove
                  </button>
                )}
                <button type="button" aria-label="Clear the selection" onClick={onClose} className="inline-flex h-11 w-11 shrink-0 items-center justify-center rounded-lg text-muted hover:bg-line hover:text-text">
                  <svg viewBox="0 0 14 14" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" aria-hidden="true">
                    <path d="m2 2 10 10M12 2 2 12" />
                  </svg>
                </button>
              </div>
            </div>
          </div>
        ) : said !== null ? (
          <div className={PLACE}>
            <p role="status" className="pick-bar rounded-2xl border border-fieldEdge bg-surface px-4 py-3 text-base text-mossLight shadow-xl shadow-ink">
              {said}
            </p>
          </div>
        ) : null,
        document.body,
      )}
      <EditMany
        open={editing}
        fics={picked}
        onClose={() => setEditing(false)}
        onDone={async (changed, failed) => {
          setEditing(false);
          await finish(changed, failed, 'changed.');
        }}
      />
      <ShelvesDialog open={shelving} fics={live} onClose={() => setShelving(false)} />
      <ConfirmDialog
        open={removing}
        title={`Remove ${plural(live.length, 'fic', 'fics')}?`}
        message="You can put them back from All fics, with the Removed filter."
        confirmLabel="Remove"
        danger
        busy={busy}
        onConfirm={() => void moveAll(api.removeFic, live.map((f) => f.id), 'removed.')}
        onCancel={() => setRemoving(false)}
      />
    </>
  );
}
