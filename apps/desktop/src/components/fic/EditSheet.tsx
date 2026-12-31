import { SITES, siteOfLink } from '../../lib/filters';
import { useEffect, useMemo, useState } from 'react';
import { api } from '../../api';
import type { FicDetail } from '../../api/types';
import { Dialog } from '../Dialog';
import { Notice } from '../Notice';
import { Picker } from '../Picker';
import { PillInput, withTyped } from '../PillInput';
import { joinPairings, splitPairings, tidyPairing } from '../../lib/pairings';
import { btnPrimary, btnSecondary, fieldCls } from '../ui';
import { errorText } from '../../lib/errors';
import { FIC_STATUS_LABEL } from '../../lib/labels';
import { useLibrary } from '../../state/LibraryContext';

// Edit details: title, author, fandoms as removable chips with suggestions, pairing, fic status and summary.
export function EditSheet({
  open,
  detail,
  onClose,
  onSaved,
}: {
  open: boolean;
  detail: FicDetail;
  onClose: () => void;
  onSaved: (message: string) => Promise<void>;
}) {
  const [title, setTitle] = useState(detail.title);
  const [author, setAuthor] = useState(detail.author);
  const [fandoms, setFandoms] = useState<string[]>(detail.fandoms.map((f) => f.name));
  const [fandomInput, setFandomInput] = useState('');
  const [known, setKnown] = useState<string[]>([]);
  const [pairings, setPairings] = useState<string[]>(splitPairings(detail.pairing));
  const [pairingInput, setPairingInput] = useState('');
  const { fics } = useLibrary();
  const knownPairings = useMemo(() => [...new Set((fics ?? []).flatMap((f) => splitPairings(f.pairing)))].sort((a, b) => a.localeCompare(b)), [fics]);
  const knownSeries = useMemo(() => [...new Set((fics ?? []).flatMap((f) => f.series.map((s) => s.name)))].sort((a, b) => a.localeCompare(b)), [fics]);
  const [status, setStatus] = useState(detail.fic_status);
  const [site, setSite] = useState(detail.site);
  const [link, setLink] = useState(detail.source_url ?? '');
  const [summary, setSummary] = useState(detail.summary ?? '');
  const [series, setSeries] = useState(detail.series[0]?.name ?? '');
  const [part, setPart] = useState(String(detail.series[0]?.part ?? ''));
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  // Each time the sheet opens, it starts from what is stored.
  useEffect(() => {
    if (!open) return;
    setTitle(detail.title);
    setAuthor(detail.author);
    setFandoms(detail.fandoms.map((f) => f.name));
    setFandomInput('');
    setPairings(splitPairings(detail.pairing));
    setPairingInput('');
    setStatus(detail.fic_status);
    setSite(detail.site);
    setLink(detail.source_url ?? '');
    setSummary(detail.summary ?? '');
    setSeries(detail.series[0]?.name ?? '');
    setPart(String(detail.series[0]?.part ?? ''));
    setError(null);
    api
      .listFandoms()
      .then((rows) => setKnown(rows.map((r) => r.name)))
      .catch(() => setKnown([]));
  }, [open, detail]);

  const save = async () => {
    if (!title.trim()) {
      setError('A fic needs a title.');
      return;
    }
    const url = link.trim();
    const moved = site !== detail.site || url !== (detail.source_url ?? '');
    if (moved && url && !siteOfLink(url)) {
      setError('The link must be a story on AO3 or FF.net.');
      return;
    }
    const was = detail.series[0];
    const name = series.trim();
    const no = part.trim() === '' ? 1 : Number(part);
    if (name && (!Number.isInteger(no) || no < 1 || no > 9999)) {
      setError('The part of a series is a whole number.');
      return;
    }
    const reseries = name !== (was?.name ?? '') || (name !== '' && no !== was?.part);
    // A name that a fic in the library has already is that same series.
    const same = (fics ?? []).flatMap((f) => f.series).find((s) => s.name.toLowerCase() === name.toLowerCase());
    setSaving(true);
    setError(null);
    try {
      await api.updateFic(detail.id, {
        title: title.trim(),
        author: author.trim(),
        fandoms: withTyped(fandoms, fandomInput),
        pairing: joinPairings(withTyped(pairings, pairingInput, tidyPairing)),
        fic_status: status,
        summary: summary.trim() || null,
        ...(reseries ? { series: [...(name ? [{ number: same?.number ?? null, name: same?.name ?? name, part: no }] : []), ...detail.series.slice(1)] } : {}),
        ...(moved ? { source: { site, url: url || null } } : {}),
      });
      await onSaved('Details saved.');
    } catch (e) {
      setError(errorText(e, 'The details could not be saved. Try again.'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} title="Edit details" full>
      <form
        className="flex flex-col gap-6"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        {error && <Notice>{error}</Notice>}
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-title" className="text-sm text-muted lg:text-base">
            Title
          </label>
          <input id="ed-title" value={title} onChange={(e) => setTitle(e.target.value)} className={fieldCls} />
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-author" className="text-sm text-muted lg:text-base">
            Author
          </label>
          <input id="ed-author" value={author} onChange={(e) => setAuthor(e.target.value)} className={fieldCls} />
        </div>
        <PillInput id="ed-fandom-input" label="Fandoms" one="fandom" values={fandoms} onChange={setFandoms} text={fandomInput} onText={setFandomInput} known={known} />
        <PillInput
          id="ed-pairing"
          label="Pairings"
          one="pairing"
          values={pairings}
          onChange={setPairings}
          text={pairingInput}
          onText={setPairingInput}
          known={knownPairings}
          tidy={tidyPairing}
        />
        <div className="flex gap-3">
          <div className="flex min-w-0 flex-1 flex-col gap-2">
            <label htmlFor="ed-series" className="text-sm text-muted lg:text-base">
              Series
            </label>
            <input id="ed-series" list="ed-series-known" value={series} placeholder="If it is part of one" onChange={(e) => setSeries(e.target.value)} className={fieldCls} />
            <datalist id="ed-series-known">
              {knownSeries.map((s) => (
                <option key={s} value={s} />
              ))}
            </datalist>
          </div>
          <div className="flex w-20 flex-col gap-2">
            <label htmlFor="ed-part" className="text-sm text-muted lg:text-base">
              Part
            </label>
            <input id="ed-part" inputMode="numeric" value={part} onChange={(e) => setPart(e.target.value)} className={fieldCls} />
          </div>
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-status" className="text-sm text-muted lg:text-base">
            Story
          </label>
          <Picker
            id="ed-status"
            value={status}
            onChange={setStatus}
            choices={(['finished', 'ongoing', 'abandoned', 'unknown'] as const).map((s) => ({ value: s, label: FIC_STATUS_LABEL[s] }))}
            className="w-full !rounded-lg !px-3"
          />
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-site" className="text-sm text-muted lg:text-base">
            Source
          </label>
          <Picker
            id="ed-site"
            value={site}
            onChange={(next) => {
              setSite(next);
              // A link to the other site no longer says where the fic is from.
              if (link && siteOfLink(link) !== next) setLink('');
            }}
            choices={SITES}
            className="w-full !rounded-lg !px-3"
          />
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-link" className="text-sm text-muted lg:text-base">
            Story link
          </label>
          <input
            id="ed-link"
            type="url"
            inputMode="url"
            value={link}
            placeholder="AO3 or FF.net link, if it has one"
            onChange={(e) => {
              setLink(e.target.value);
              setSite(siteOfLink(e.target.value) ?? site);
            }}
            className={fieldCls}
          />
        </div>
        <div className="flex flex-col gap-2">
          <label htmlFor="ed-summary" className="text-sm text-muted lg:text-base">
            Summary
          </label>
          <textarea
            id="ed-summary"
            rows={5}
            value={summary}
            onChange={(e) => setSummary(e.target.value)}
            className="w-full rounded-lg border border-fieldEdge bg-field px-3 py-2 text-base text-text focus:border-moss focus:outline-none"
          />
        </div>
        <div className="flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
          <button type="button" onClick={onClose} className={btnSecondary}>
            Cancel
          </button>
          <button type="submit" disabled={saving} className={btnPrimary}>
            Save
          </button>
        </div>
      </form>
    </Dialog>
  );
}
