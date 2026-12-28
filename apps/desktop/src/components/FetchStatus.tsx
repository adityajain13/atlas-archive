import { useFetch } from '../state/FetchContext';
import { useImport } from '../state/ImportContext';
import { Globe } from './Globe';
import { formatNumber } from '../lib/format';

// Shows the pasted-link fetch in the header while it runs. "Needs you" is moss, the one colour that asks for attention.
export function FetchStatus() {
  const { summary, rows } = useFetch();
  const { sheetOpen, openSheet } = useImport();
  if (sheetOpen) return null;
  if (summary.needsYou) {
    return (
      <button type="button" onClick={openSheet} className="inline-flex min-h-11 items-center whitespace-nowrap rounded-lg px-3 text-sm font-semibold text-moss hover:underline lg:text-base">
        Needs you
      </button>
    );
  }
  if (summary.running === 0) {
    // Fics sent from the browser have no sheet open to say that one did not work.
    const failed = rows.filter((r) => r.state.status === 'failed').length;
    if (failed === 0) return null;
    return (
      <button type="button" onClick={openSheet} className="inline-flex min-h-11 items-center whitespace-nowrap rounded-lg px-3 text-sm text-warnLight hover:underline lg:text-base">
        {formatNumber(failed)} not added
      </button>
    );
  }
  const at = Math.min(summary.finished + 1, rows.length);
  return (
    <button type="button" onClick={openSheet} className="inline-flex min-h-11 items-center gap-2 whitespace-nowrap rounded-lg px-3 text-sm text-mossLight hover:underline lg:text-base">
      <Globe />
      Getting {formatNumber(at)} of {formatNumber(rows.length)}
    </button>
  );
}
