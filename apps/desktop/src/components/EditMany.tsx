import { useEffect, useMemo, useState } from 'react';
import { api } from '../api';
import type { FicPatch, FicStatus, FicSummary } from '../api/types';
import { formatNumber, plural } from '../lib/format';
import { FIC_STATUS_LABEL } from '../lib/labels';
import { joinPairings, splitPairings, tidyPairing } from '../lib/pairings';
import { useLibrary } from '../state/LibraryContext';
import { Dialog } from './Dialog';
import { Picker } from './Picker';
import { PillInput, withTyped } from './PillInput';
import { btnPrimary, btnSecondary, fieldCls } from './ui';

type How = 'add' | 'only';

export interface ManyChanges {
  author: string;
  fandoms: string[];
  fandomsHow: How;
  pairings: string[];
  pairingsHow: How;
  status: FicStatus | '';
}

const NO_FANDOM = 'no fandom';
const merged = (have: string[], more: string[]) => more.reduce((l, n) => (l.some((x) => x.toLowerCase() === n.toLowerCase()) ? l : [...l, n]), have);

// What changes for one fic. A field left empty is left as it is, and null means that nothing changes.
export function patchFor(fic: FicSummary, c: ManyChanges): FicPatch | null {
  const patch: FicPatch = {};
  const author = c.author.trim();
  if (author && author !== fic.author) patch.author = author;
  if (c.fandoms.length > 0) {
    const have = fic.fandoms.map((f) => f.name);
    const next = c.fandomsHow === 'only' ? c.fandoms : merged(have.filter((n) => n.toLowerCase() !== NO_FANDOM), c.fandoms);
    if (next.join('\n') !== have.join('\n')) patch.fandoms = next;
  }
  if (c.pairings.length > 0) {
    const next = joinPairings(c.pairingsHow === 'only' ? c.pairings : merged(splitPairings(fic.pairing), c.pairings));
    if (next !== fic.pairing) patch.pairing = next;
  }
  if (c.status && c.status !== fic.fic_status) patch.fic_status = c.status;
  return Object.keys(patch).length > 0 ? patch : null;
}

const HOW: { value: How; label: string }[] = [
  { value: 'add', label: 'Add to what each fic has' },
  { value: 'only', label: 'Replace what each fic has' },
];

// Edits several fics at once. Only the fields that are filled in change.
export function EditMany({ open, fics, onClose, onDone }: { open: boolean; fics: FicSummary[]; onClose: () => void; onDone: (changed: number, failed: number[]) => Promise<void> }) {
  const { fics: all } = useLibrary();
  const [author, setAuthor] = useState('');
  const [fandoms, setFandoms] = useState<string[]>([]);
  const [fandomText, setFandomText] = useState('');
  const [fandomsHow, setFandomsHow] = useState<How>('add');
  const [pairings, setPairings] = useState<string[]>([]);
  const [pairingText, setPairingText] = useState('');
  const [pairingsHow, setPairingsHow] = useState<How>('add');
  const [status, setStatus] = useState<FicStatus | ''>('');
  const [known, setKnown] = useState<string[]>([]);
  // The number done while it saves.
  const [at, setAt] = useState<number | null>(null);
  const knownPairings = useMemo(() => [...new Set((all ?? []).flatMap((f) => splitPairings(f.pairing)))].sort((a, b) => a.localeCompare(b)), [all]);

  useEffect(() => {
    if (!open) return;
    setAuthor('');
    setFandoms([]);
    setFandomText('');
    setFandomsHow('add');
    setPairings([]);
    setPairingText('');
    setPairingsHow('add');
    setStatus('');
    setAt(null);
    api
      .listFandoms()
      .then((rows) => setKnown(rows.map((r) => r.name)))
      .catch(() => setKnown([]));
  }, [open]);

  const changes: ManyChanges = {
    author,
    fandoms: withTyped(fandoms, fandomText),
    fandomsHow,
    pairings: withTyped(pairings, pairingText, tidyPairing),
    pairingsHow,
    status,
  };
  const work = fics.flatMap((f) => {
    const patch = patchFor(f, changes);
    return patch ? [{ id: f.id, patch }] : [];
  });

  const save = async () => {
    const failed: number[] = [];
    for (const [i, w] of work.entries()) {
      setAt(i);
      try {
        await api.updateFic(w.id, w.patch);
      } catch {
        // The others still go on; the ones that failed stay selected.
        failed.push(w.id);
      }
    }
    await onDone(work.length - failed.length, failed);
  };

  const saving = at !== null;
  return (
    <Dialog open={open} onClose={onClose} title={`Edit ${plural(fics.length, 'fic', 'fics')}`} full dismissable={!saving}>
      <form
        className="flex flex-col gap-6"
        onSubmit={(e) => {
          e.preventDefault();
          if (work.length > 0 && !saving) void save();
        }}
      >
        <p className="text-base text-muted">Only what you fill in changes.</p>
        <div className="flex flex-col gap-3">
          <PillInput id="many-fandom" label="Fandoms" one="fandom" values={fandoms} onChange={setFandoms} text={fandomText} onText={setFandomText} known={known} />
          {changes.fandoms.length > 0 && <Picker label="What happens to the fandoms" value={fandomsHow} onChange={setFandomsHow} choices={HOW} />}
        </div>
        <div className="flex flex-col gap-3">
          <PillInput
            id="many-pairing"
            label="Pairings"
            one="pairing"
            values={pairings}
            onChange={setPairings}
            text={pairingText}
            onText={setPairingText}
            known={knownPairings}
            tidy={tidyPairing}
          />
          {changes.pairings.length > 0 && <Picker label="What happens to the pairings" value={pairingsHow} onChange={setPairingsHow} choices={HOW} />}
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="many-author" className="text-sm text-muted lg:text-base">
            Author
          </label>
          <input id="many-author" value={author} placeholder="Leave as it is" autoComplete="off" onChange={(e) => setAuthor(e.target.value)} className={fieldCls} />
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="many-status" className="text-sm text-muted lg:text-base">
            Story
          </label>
          <Picker
            id="many-status"
            value={status}
            onChange={setStatus}
            choices={[{ value: '' as FicStatus | '', label: 'Leave as it is' }, ...(['finished', 'ongoing', 'abandoned', 'unknown'] as const).map((s) => ({ value: s as FicStatus | '', label: FIC_STATUS_LABEL[s] }))]}
            className="w-full !rounded-lg !px-3"
          />
        </div>
        <div className="flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
          <button type="button" disabled={saving} onClick={onClose} className={btnSecondary}>
            Cancel
          </button>
          <button type="submit" disabled={saving || work.length === 0} className={btnPrimary}>
            {saving ? `Saving ${formatNumber(at + 1)} of ${formatNumber(work.length)}` : work.length > 0 ? `Change ${plural(work.length, 'fic', 'fics')}` : 'Save'}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
