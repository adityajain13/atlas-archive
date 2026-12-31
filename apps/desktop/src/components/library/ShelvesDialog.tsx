import { useState } from 'react';
import { api } from '../../api';
import type { FicSummary } from '../../api/types';
import { errorText } from '../../lib/errors';
import { plural } from '../../lib/format';
import { shelfNames } from '../../lib/shelves';
import { useLibrary } from '../../state/LibraryContext';
import { Dialog } from '../Dialog';
import { Notice } from '../Notice';
import { btnPrimary, btnSecondary, fieldCls } from '../ui';

// Which of the person's own shelves the fics stand on. A tick is saved at once.
export function ShelvesDialog({ open, fics, onClose }: { open: boolean; fics: FicSummary[]; onClose: () => void }) {
  return (
    <Dialog open={open} onClose={onClose} title={fics.length === 1 ? 'Shelves' : `Shelves for ${plural(fics.length, 'fic', 'fics')}`}>
      <Body fics={fics} onClose={onClose} />
    </Dialog>
  );
}

function Body({ fics, onClose }: { fics: FicSummary[]; onClose: () => void }) {
  const { fics: all, reload } = useLibrary();
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // A shelf stays in the list when its last fic is taken off it here, so a wrong press can be put right.
  const [seen, setSeen] = useState<string[]>(() => shelfNames(all ?? []));
  const names = [...new Set([...seen, ...shelfNames(all ?? [])])].sort((a, b) => a.localeCompare(b, 'en', { sensitivity: 'base', numeric: true }));
  // The newest state of these fics, as the dialog stays open after a change.
  const now = (all ?? []).filter((f) => fics.some((x) => x.id === f.id));

  const put = async (shelf: string, on: boolean) => {
    setBusy(true);
    setError(null);
    try {
      await api.shelve(
        fics.map((f) => f.id),
        shelf,
        on,
      );
      setSeen(names);
      await reload();
      return true;
    } catch (e) {
      setError(errorText(e, 'The shelf could not be changed. Try again.'));
      return false;
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-6">
      {error && <Notice>{error}</Notice>}
      {names.length > 0 && (
        <ul className="-mx-2 flex max-h-[40vh] flex-col overflow-y-auto">
          {names.map((shelf) => {
            const on = now.filter((f) => f.shelves.includes(shelf)).length;
            const every = on > 0 && on === now.length;
            return (
              <li key={shelf}>
                <label className="flex min-h-12 cursor-pointer items-center gap-3 rounded-lg px-2 text-base hover:bg-line/40">
                  <input
                    type="checkbox"
                    disabled={busy}
                    checked={every}
                    ref={(el) => {
                      if (el) el.indeterminate = on > 0 && !every;
                    }}
                    onChange={() => void put(shelf, !every)}
                    className="atlas-check"
                  />
                  <span className="min-w-0 truncate">{shelf}</span>
                  {on > 0 && !every && <span className="ml-auto shrink-0 text-sm text-muted">{on} of them</span>}
                </label>
              </li>
            );
          })}
        </ul>
      )}
      <form
        className="flex flex-col gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) void put(name.trim(), true).then((ok) => ok && setName(''));
        }}
      >
        <label htmlFor="new-shelf" className="text-sm text-muted lg:text-base">
          New shelf
        </label>
        <div className="flex gap-2">
          <input id="new-shelf" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} placeholder="Comfort rereads" className={fieldCls} />
          <button type="submit" disabled={busy || !name.trim()} className={btnSecondary}>
            Make
          </button>
        </div>
      </form>
      <button type="button" onClick={onClose} className={`${btnPrimary} sm:self-end`}>
        Done
      </button>
    </div>
  );
}
