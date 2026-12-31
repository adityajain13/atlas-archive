import { useEffect, useRef } from 'react';
import type { FixRef, PassageItem } from '../../api/types';
import { Notice } from '../Notice';
import { btnLinkText, btnSecondary } from '../ui';

export type ReviewTab = 'notes' | 'typos' | 'fandoms';
// Each list tells how many rows wait for an answer.
export type OnLeft = (tab: ReviewTab, n: number) => void;

export interface ListProps {
  active: boolean;
  // The review of one fic alone.
  ficId: number | undefined;
  onLeft: OnLeft;
}

// The names of the rows, also in the save queue.
export const noteKey = (i: PassageItem) => `note:${i.fic_id}:${i.id}`;
export const fixKey = (i: FixRef) => `fix:${i.fic_id}:${i.key}`;
export const refOf = (i: FixRef): FixRef => ({ fic_id: i.fic_id, key: i.key });

// Reads a list at the start, and again when the library's own count changes. While the person is answering, each saved
// answer changes the count, so the reading waits until that has been still for a moment.
export function useReload(load: () => Promise<unknown>, count: number) {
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

// In place of a list that could not be read.
export function Unread({ problem, onRetry }: { problem: string; onRetry: () => void }) {
  return (
    <div className="flex flex-col gap-4 pt-6">
      <Notice>{problem}</Notice>
      <div>
        <button type="button" onClick={onRetry} className={btnSecondary}>
          Try again
        </button>
      </div>
    </div>
  );
}

// What the last answer was, with its Undo.
export function Said({ text, disabled = false, onUndo, className = '' }: { text: string; disabled?: boolean; onUndo: () => void; className?: string }) {
  return (
    <p role="status" className={`text-text ${className}`}>
      {text}{' '}
      <button type="button" onClick={onUndo} disabled={disabled} className={btnLinkText}>
        Undo
      </button>
    </p>
  );
}
