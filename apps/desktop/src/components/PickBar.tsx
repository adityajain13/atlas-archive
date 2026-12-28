import { createPortal } from 'react-dom';
import { formatNumber } from '../lib/format';
import { btnSecondary } from './ui';

// The tick in the corner of a row that can be picked.
export function PickBox({ label, picked, onPick }: { label: string; picked: boolean; onPick: (run: boolean) => void }) {
  return (
    <input
      type="checkbox"
      aria-label={label}
      checked={picked}
      onChange={(e) => onPick((e.nativeEvent as unknown as MouseEvent).shiftKey === true)}
      className="atlas-check absolute right-5 top-5"
    />
  );
}

export const pickedCls = (picked: boolean) => (picked ? 'bg-mossDeep' : 'bg-surface');

// What to do with the picked rows. It stands at the bottom of the window, over the bar of a phone.
export function PickBar({ count, actions, onClear }: { count: number; actions: { label: string; run: () => void }[]; onClear: () => void }) {
  if (count === 0) return null;
  return (
    <>
      {/* Room under the list, so that the last row can be scrolled clear of the bar. */}
      <div aria-hidden="true" className="h-20" />
      {createPortal(
        <div className="pointer-events-none fixed inset-x-0 bottom-[calc(3.5rem+env(safe-area-inset-bottom))] z-20 flex justify-center px-4 lg:bottom-6">
          <div role="region" aria-label="Selected parts" className="pick-bar pointer-events-auto flex items-center gap-2 rounded-2xl border border-fieldEdge bg-surface p-2 shadow-xl shadow-ink">
            <p aria-live="polite" className="whitespace-nowrap px-2 text-base tabular-nums text-text">
              {formatNumber(count)} selected
            </p>
            {actions.map((a) => (
              <button key={a.label} type="button" onClick={a.run} className={btnSecondary}>
                {a.label}
              </button>
            ))}
            <button type="button" aria-label="Clear the selection" onClick={onClear} className="inline-flex h-11 w-11 shrink-0 items-center justify-center rounded-lg text-muted hover:bg-line hover:text-text">
              <svg viewBox="0 0 14 14" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" aria-hidden="true">
                <path d="m2 2 10 10M12 2 2 12" />
              </svg>
            </button>
          </div>
        </div>,
        document.body,
      )}
    </>
  );
}
