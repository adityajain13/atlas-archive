import { useEffect, useState } from 'react';
import { api } from '../../api';
import { errorText } from '../../lib/errors';
import { useLibrary } from '../../state/LibraryContext';
import { Dialog } from '../Dialog';
import { Notice } from '../Notice';
import { btnDangerText, btnPrimary, fieldCls } from '../ui';

// Another name for one of the person's own shelves, or the shelf taken away. shelf: null when it is shut.
export function RenameShelf({ shelf, taken, onClose }: { shelf: string | null; taken: string[]; onClose: () => void }) {
  const { reload } = useLibrary();
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    setName(shelf ?? '');
    setError(null);
  }, [shelf]);
  const next = name.trim();
  const joins = taken.find((t) => t !== shelf && t.toLowerCase() === next.toLowerCase());

  const change = async (to: string | null) => {
    if (shelf === null) return;
    setBusy(true);
    setError(null);
    try {
      await api.renameShelf(shelf, to);
      await reload();
      onClose();
    } catch (e) {
      setError(errorText(e, 'The shelf could not be changed. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={shelf !== null} onClose={onClose} title="Edit shelf">
      <form
        className="flex flex-col gap-6"
        onSubmit={(e) => {
          e.preventDefault();
          void change(joins ?? next);
        }}
      >
        {error && <Notice>{error}</Notice>}
        <div className="flex flex-col gap-2">
          <label htmlFor="shelf-name" className="text-sm text-muted lg:text-base">
            Name
          </label>
          <input id="shelf-name" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} className={fieldCls} />
          {joins && <p className="text-sm text-muted lg:text-base">You have a shelf with this name. The two become one.</p>}
        </div>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <button type="button" disabled={busy} onClick={() => void change(null)} className={btnDangerText}>
            Take the shelf away
          </button>
          <button type="submit" disabled={busy || !next || next === shelf} className={btnPrimary}>
            {joins ? 'Join them' : 'Save'}
          </button>
        </div>
        <p className="text-sm text-muted lg:text-base">The fics stay in the library either way.</p>
      </form>
    </Dialog>
  );
}
