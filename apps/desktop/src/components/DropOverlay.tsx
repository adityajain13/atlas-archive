import { useImport } from '../state/ImportContext';

// The whole window takes a drop. While files are over it, this shows where they will go.
export function DropOverlay() {
  const { dragging } = useImport();
  if (!dragging) return null;
  return (
    <div className="pointer-events-none fixed inset-0 z-40 flex items-center justify-center bg-ink/80 p-6" aria-hidden="true">
      <div className="flex w-full max-w-md flex-col items-center gap-2 rounded-2xl border-2 border-dashed border-moss bg-surface px-6 py-10 text-center">
        <p className="text-xl font-semibold tracking-tight">Drop to add fics</p>
        <p className="text-sm text-muted lg:text-base">Files, or a folder such as a Calibre library, can go anywhere in this window.</p>
      </div>
    </div>
  );
}
