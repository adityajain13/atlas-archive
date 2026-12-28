import { useEffect, useId, useLayoutEffect, useRef, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { registerBack } from '../lib/backStack';

// Nested dialogs share one scroll lock, so closing the inner one does not unlock the page under the outer one.
let lockCount = 0;
let savedOverflow = '';
function lockPage(): () => void {
  if (lockCount === 0) {
    savedOverflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
  }
  lockCount += 1;
  return () => {
    lockCount -= 1;
    if (lockCount === 0) document.body.style.overflow = savedOverflow;
  };
}

const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export function focusables(root: HTMLElement): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE));
}

interface DialogProps {
  open: boolean;
  onClose: () => void;
  title: string;
  children: ReactNode;
  // A sheet slides up on phones and is a centred dialog on desktop. A full sheet opens at full height so a sheet that
  // loads its data does not jump.
  full?: boolean;
  alert?: boolean;
  // Escape and the backdrop close the dialog unless this is set (a dialog that must be answered).
  dismissable?: boolean;
  testId?: string;
}

// A modal with a focus trap, Escape, focus returned to where it came from, and the page behind locked.
export function Dialog({ open, onClose, title, children, full = false, alert = false, dismissable = true, testId }: DialogProps) {
  const id = useId();
  const panel = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useLayoutEffect(() => {
    if (!open) return;
    const returnTo = document.activeElement as HTMLElement | null;
    const unlock = lockPage();
    const root = panel.current;
    const first = root?.querySelector<HTMLElement>('[data-autofocus]') ?? (root ? focusables(root)[0] : null);
    first?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && dismissable) {
        e.preventDefault();
        e.stopPropagation();
        onCloseRef.current();
        return;
      }
      if (e.key !== 'Tab' || !root) return;
      const items = focusables(root);
      if (items.length === 0) {
        e.preventDefault();
        return;
      }
      const firstEl = items[0];
      const lastEl = items[items.length - 1];
      if (e.shiftKey && (document.activeElement === firstEl || !root.contains(document.activeElement))) {
        e.preventDefault();
        lastEl.focus();
      } else if (!e.shiftKey && (document.activeElement === lastEl || !root.contains(document.activeElement))) {
        e.preventDefault();
        firstEl.focus();
      }
    };
    document.addEventListener('keydown', onKey, true);
    return () => {
      document.removeEventListener('keydown', onKey, true);
      unlock();
      if (returnTo && document.contains(returnTo)) returnTo.focus();
    };
  }, [open, dismissable]);

  // The Android back button closes a dismissable dialog, the same as Escape does.
  useEffect(() => {
    if (!open || !dismissable) return;
    return registerBack(() => onCloseRef.current());
  }, [open, dismissable]);

  if (!open) return null;

  return createPortal(
    <div className="fixed inset-0 z-50 lg:flex lg:items-center lg:justify-center lg:p-10" data-testid={testId}>
      <div className="backdrop-enter absolute inset-0 bg-ink/70" onClick={dismissable ? () => onClose() : undefined} aria-hidden="true" />
      <div
        ref={panel}
        role={alert ? 'alertdialog' : 'dialog'}
        aria-modal="true"
        aria-labelledby={`${id}-title`}
        className={[
          'absolute inset-x-0 bottom-0 z-10 flex flex-col overflow-hidden rounded-t-2xl border border-line bg-surface lg:relative lg:inset-auto lg:w-full lg:max-w-xl lg:rounded-2xl',
          full ? 'h-[75vh] lg:h-auto lg:max-h-[85vh]' : 'max-h-[75vh] lg:max-h-[85vh]',
          'sheet-enter',
        ].join(' ')}
      >
        <div className="flex items-center justify-between gap-4 border-b border-line px-5 py-4 lg:px-6">
          <h2 id={`${id}-title`} className="text-lg font-semibold tracking-tight lg:text-xl">
            {title}
          </h2>
          {dismissable && (
            <button type="button" onClick={onClose} className="inline-flex min-h-11 items-center rounded-lg px-3 text-sm text-muted hover:bg-line lg:text-base">
              Close
            </button>
          )}
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-5 lg:px-6">{children}</div>
      </div>
    </div>,
    document.body,
  );
}
