import { useState } from 'react';
import { api } from '../api';
import { errorText } from '../lib/errors';
import { formatNumber, plural } from '../lib/format';
import { isAndroid } from '../lib/platform';
import { useFetch } from '../state/FetchContext';
import { useImport } from '../state/ImportContext';
import { Dialog } from './Dialog';
import { Notice } from './Notice';
import { btnPrimary, btnSecondary } from './ui';
import { Results } from './add/Results';
import { WantedSection } from './add/Wanted';
import { LinksSection } from './add/Links';
import { AccountsSection } from './add/Accounts';

// Add fics: paste links, or choose files and watch their progress. Closing it does not stop an import or a fetch.
export function AddFicsSheet() {
  const { sheetOpen, closeSheet, running, progress, results, error, start, cancel, dismissResults, copying, queued, quiet } = useImport();
  const [pickError, setPickError] = useState<string | null>(null);
  const [picking, setPicking] = useState(false);

  const choose = async (kind: 'files' | 'folder') => {
    setPickError(null);
    setPicking(true);
    try {
      const picked = kind === 'files' ? await api.pickFiles() : await api.pickFolder();
      if (picked && picked.length) {
        dismissResults();
        await start(picked);
      }
    } catch (e) {
      setPickError(errorText(e, 'The files could not be chosen. Try again.'));
    } finally {
      setPicking(false);
    }
  };

  const fraction = progress && progress.total > 0 ? Math.round((progress.done / progress.total) * 100) : 0;
  const finishedAll = !running && results !== null;
  const showingProgress = running && progress && !quiet;
  // File progress and results take the sheet for themselves, unless fics are being fetched as well.
  const filesAtWork = showingProgress || finishedAll || (!running && copying !== null);
  const { rows } = useFetch();

  return (
    <Dialog open={sheetOpen} onClose={closeSheet} title="Add fics" full testId="add-fics">
      <div className="flex flex-col gap-8">
        {(!filesAtWork || rows.length > 0) && <LinksSection />}
        <WantedSection />
        {!filesAtWork && !isAndroid() && <AccountsSection />}

        <div className={filesAtWork ? 'order-first flex flex-col gap-6' : 'flex flex-col gap-6 border-t border-line pt-6'}>
          {!filesAtWork && <h3 className="text-base font-medium">Or add files you have</h3>}
          {pickError && <Notice>{pickError}</Notice>}
          {error && <Notice>{error}</Notice>}

          {!running && !results && copying !== null && (
            <p className="text-base" aria-live="polite">
              Copying files, {formatNumber(copying)} so far
            </p>
          )}

          {!running && !results && copying === null && (
            <div className="flex flex-col gap-6">
              <p className="text-base text-muted lg:text-base">
                {isAndroid()
                  ? 'You can also share an EPUB to this app. For the Download folder, choose files: Android keeps the folder itself closed to apps.'
                  : 'Files or folders can also be dropped anywhere in this window, a Calibre library folder included.'}
              </p>
              <div className="flex flex-wrap gap-3">
                <button type="button" disabled={picking} onClick={() => choose('files')} className={btnSecondary}>
                  Choose files
                </button>
                <button type="button" disabled={picking} onClick={() => choose('folder')} className={btnSecondary}>
                  Choose a folder
                </button>
              </div>
            </div>
          )}

          {showingProgress && (
            <div className="flex flex-col gap-4">
              <p className="text-xl font-semibold tracking-tight" aria-live="polite">
                {formatNumber(progress.done)} of {formatNumber(progress.total)}
              </p>
              <div
                role="progressbar"
                aria-label="Adding fics"
                aria-valuemin={0}
                aria-valuemax={progress.total}
                aria-valuenow={progress.done}
                className="h-2 w-full overflow-hidden rounded-full bg-field"
              >
                <div className="h-full bg-moss" style={{ width: `${fraction}%` }} />
              </div>
              <p className="truncate text-sm text-muted lg:text-base">{progress.current ?? 'Finishing'}</p>
              {queued > 0 && <p className="text-sm text-muted lg:text-base">{plural(queued, 'more batch', 'more batches')} waiting after this one.</p>}
              <div className="flex flex-col gap-3 pt-2 sm:flex-row">
                <button type="button" onClick={cancel} className={btnSecondary}>
                  Cancel
                </button>
                <button type="button" onClick={closeSheet} className={btnSecondary}>
                  Keep adding in the background
                </button>
              </div>
            </div>
          )}

          {finishedAll && results && (
            <div className="flex flex-col gap-6">
              <Results results={results} />
              <div className="flex justify-end">
                <button
                  type="button"
                  onClick={() => {
                    dismissResults();
                    closeSheet();
                  }}
                  className={btnPrimary}
                >
                  Done
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    </Dialog>
  );
}
