import { Dialog } from './Dialog';
import { btnDanger, btnPrimary, btnSecondary } from './ui';

interface ConfirmProps {
  open: boolean;
  title: string;
  message: string;
  confirmLabel: string;
  cancelLabel?: string;
  danger?: boolean;
  busy?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

// A question with two answers. A destructive one starts on Cancel, so Enter does not delete by accident.
export function ConfirmDialog({ open, title, message, confirmLabel, cancelLabel = 'Cancel', danger = false, busy = false, onConfirm, onCancel }: ConfirmProps) {
  return (
    <Dialog open={open} onClose={onCancel} title={title} alert>
      <p className="text-base text-text">{message}</p>
      <div className="mt-6 flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
        <button type="button" data-autofocus={danger ? true : undefined} onClick={onCancel} className={btnSecondary}>
          {cancelLabel}
        </button>
        <button type="button" disabled={busy} onClick={onConfirm} className={danger ? btnDanger : btnPrimary}>
          {confirmLabel}
        </button>
      </div>
    </Dialog>
  );
}
