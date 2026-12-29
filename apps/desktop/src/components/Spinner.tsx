import { useSavingCount } from '../lib/saveQueue';
import { formatNumber } from '../lib/format';

export function Spinner() {
  return <span aria-hidden="true" className="spinner" />;
}

// A small mark over the list while answers are being saved, wherever the person has scrolled to.
export function Saving() {
  const n = useSavingCount();
  if (n === 0) return null;
  return (
    <div role="status" className="saving pointer-events-none fixed right-4 top-[calc(7.25rem+var(--strip,0px))] z-20 inline-flex items-center gap-2 rounded-full border border-line bg-surface px-4 py-2 text-sm text-muted lg:right-10 lg:text-base">
      <Spinner />
      {n === 1 ? 'Saving' : `Saving ${formatNumber(n)}`}
    </div>
  );
}
