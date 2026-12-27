import { useFetch } from '../state/FetchContext';
import { useImport } from '../state/ImportContext';
import { formatNumber } from '../lib/format';

// Shows the pasted-link fetch in the header while it runs. "Needs you" is moss, the one colour that asks for attention.
export function FetchStatus() {
  const { summary, rows } = useFetch();
  const { sheetOpen, openSheet } = useImport();
  if (sheetOpen) return null;
  if (summary.needsYou) {
    return (
      <button type="button" onClick={openSheet} className="inline-flex min-h-11 items-center rounded-lg px-3 text-sm font-semibold text-moss hover:underline lg:text-base">
        Needs you
      </button>
    );
  }
  if (summary.running === 0) return null;
  const at = Math.min(summary.finished + 1, rows.length);
  return (
    <button type="button" onClick={openSheet} className="inline-flex min-h-11 items-center rounded-lg px-3 text-sm text-mossLight hover:underline lg:text-base">
      Getting {formatNumber(at)} of {formatNumber(rows.length)}
    </button>
  );
}
