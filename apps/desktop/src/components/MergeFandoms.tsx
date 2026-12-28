import { useEffect, useState } from 'react';
import { api } from '../api';
import type { FandomRow } from '../api/types';
import type { FandomGroup } from '../lib/fandomGroups';
import { errorText } from '../lib/errors';
import { formatNumber, plural } from '../lib/format';
import { fold } from '../lib/fold';
import { Dialog } from './Dialog';
import { Notice } from './Notice';
import { btnPrimary, btnSecondary, chipCls, fieldCls } from './ui';

// Picks fandoms to show as one, and the name they get. `start` is what is ticked when it opens.
export function MergeSheet({ start, all, onClose, onSaved }: { start: FandomGroup | null; all: FandomRow[]; onClose: () => void; onSaved: () => Promise<void> }) {
  const [picked, setPicked] = useState<number[]>([]);
  // Empty until the person writes one: then the biggest of the chosen fandoms gives the name.
  const [name, setName] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!start) return;
    setPicked(start.rows.map((r) => r.id));
    setName(start.name || null);
    setQuery('');
    setError(null);
  }, [start]);

  const chosen = all.filter((r) => picked.includes(r.id));
  const biggest = [...chosen].sort((a, b) => b.fics - a.fics)[0];
  const final = (name ?? biggest?.name ?? '').trim();
  // The ticked ones first, as they were when the sheet opened, so that a row does not jump when it is ticked.
  const first = new Set(start?.rows.map((r) => r.id));
  const q = fold(query.trim());
  const rows = [...all].sort((a, b) => Number(first.has(b.id)) - Number(first.has(a.id))).filter((r) => !q || fold(r.name).includes(q));
  // One fandom is enough when it goes into another name.
  const ready = final !== '' && (chosen.length > 1 || (chosen.length === 1 && final.toLowerCase() !== chosen[0].name.toLowerCase()));

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.mergeFandoms(picked, final);
      await onSaved();
    } catch (e) {
      setError(errorText(e, 'The fandoms could not be merged. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={start !== null} onClose={onClose} title="Merge fandoms" full>
      <form
        className="flex flex-col gap-6"
        onSubmit={(e) => {
          e.preventDefault();
          if (ready && !busy) void save();
        }}
      >
        {error && <Notice>{error}</Notice>}
        <div className="flex flex-col gap-2">
          <label htmlFor="merge-find" className="text-sm text-muted lg:text-base">
            Fandoms to merge
          </label>
          <input id="merge-find" value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && e.preventDefault()} placeholder="Search fandoms" className={fieldCls} />
          <ul className="max-h-64 divide-y divide-line overflow-y-auto rounded-lg border border-line">
            {rows.map((r) => (
              <li key={r.id}>
                <label className="flex min-h-11 cursor-pointer items-center gap-3 px-3 py-2 hover:bg-line">
                  <input
                    type="checkbox"
                    className="atlas-check shrink-0"
                    checked={picked.includes(r.id)}
                    onChange={() => setPicked((p) => (p.includes(r.id) ? p.filter((x) => x !== r.id) : [...p, r.id]))}
                  />
                  <span className="min-w-0 flex-1 break-words">{r.name}</span>
                  <span className="shrink-0 text-sm tabular-nums text-muted">{formatNumber(r.fics)}</span>
                </label>
              </li>
            ))}
            {rows.length === 0 && <li className="px-3 py-3 text-muted">No fandom with that name.</li>}
          </ul>
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="merge-name" className="text-sm text-muted lg:text-base">
            Show them as
          </label>
          <input id="merge-name" value={name ?? biggest?.name ?? ''} onChange={(e) => setName(e.target.value)} className={fieldCls} />
          {chosen.length > 1 && (
            <div role="group" aria-label="Names to use" className="flex flex-wrap gap-2">
              {chosen.slice(0, 8).map((r) => (
                <button key={r.id} type="button" aria-pressed={final.toLowerCase() === r.name.toLowerCase()} onClick={() => setName(r.name)} className={chipCls}>
                  {r.name}
                </button>
              ))}
            </div>
          )}
        </div>
        <p className="text-sm text-muted lg:text-base">Fics you add later follow the merge. You can take a fandom out again at any time.</p>
        <div className="flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
          <button type="button" onClick={onClose} className={btnSecondary}>
            Cancel
          </button>
          <button type="submit" disabled={!ready || busy} className={btnPrimary}>
            {busy ? 'Merging' : chosen.length > 1 ? `Merge ${plural(chosen.length, 'fandom')}` : 'Merge'}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

// The names merged into one fandom, each with a way out.
export function MergedSheet({ fandom, onClose, onChanged }: { fandom: FandomRow | null; onClose: () => void; onChanged: () => Promise<void> }) {
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => setError(null), [fandom?.id]);

  const takeOut = async (name: string) => {
    setBusy(name);
    setError(null);
    try {
      await api.unmergeFandom(name);
      await onChanged();
    } catch (e) {
      setError(errorText(e, 'The fandom could not be taken out. Try again.'));
    } finally {
      setBusy(null);
    }
  };

  return (
    <Dialog open={fandom !== null} onClose={onClose} title={`Merged into ${fandom?.name ?? ''}`}>
      {error && <Notice className="mb-4">{error}</Notice>}
      <ul className="divide-y divide-line">
        {fandom?.merged.map((name) => (
          <li key={name} className="flex items-center justify-between gap-4 py-2">
            <span className="min-w-0 break-words">{name}</span>
            <button type="button" disabled={busy !== null} onClick={() => void takeOut(name)} className={`${btnSecondary} shrink-0`}>
              Take out
            </button>
          </li>
        ))}
      </ul>
    </Dialog>
  );
}
