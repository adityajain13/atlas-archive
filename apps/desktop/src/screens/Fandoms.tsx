import { useEffect, useMemo, useState } from 'react';
import { api } from '../api';
import type { FandomRow } from '../api/types';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { Dialog } from '../components/Dialog';
import { MergedSheet, MergeSheet } from '../components/MergeFandoms';
import { Loading } from '../components/Loading';
import { Notice } from '../components/Notice';
import { btnPrimary, btnSecondary, fieldCls } from '../components/ui';
import { errorText } from '../lib/errors';
import { groupKey, similarFandoms, type FandomGroup } from '../lib/fandomGroups';
import { FANDOM_PRESETS } from '../lib/palette';
import { plural } from '../lib/format';
import { useLibrary } from '../state/LibraryContext';

// A sample cover in the fandom's colour, drawn in CSS. The colour is data, so it is set inline.
function SampleCover({ colour, name }: { colour: string; name: string }) {
  return (
    <div style={{ backgroundColor: colour }} aria-hidden="true" className="flex aspect-[2/3] w-28 flex-col rounded-lg p-3 text-text">
      <span className="text-xs">{name}</span>
      <span className="mt-2 text-sm font-semibold leading-tight">A sample title</span>
      <span className="mt-auto h-px w-full bg-text/40" />
      <span className="my-1 h-px w-full bg-text/25" />
      <span className="text-xs">Sample author</span>
    </div>
  );
}

function ColourSheet({ fandom, onClose, onSaved }: { fandom: FandomRow | null; onClose: () => void; onSaved: () => Promise<void> }) {
  const [colour, setColour] = useState('#44494a');
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (fandom) {
      setColour(fandom.colour);
      setError(null);
    }
  }, [fandom]);

  const save = async () => {
    if (!fandom) return;
    setSaving(true);
    setError(null);
    try {
      await api.setFandomColour(fandom.id, colour);
      await onSaved();
    } catch (e) {
      setError(errorText(e, 'The colour could not be saved. Try again.'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={fandom !== null} onClose={onClose} title={fandom ? `Colour for ${fandom.name}` : 'Colour'} full>
      {fandom && (
        <div className="flex flex-col gap-6">
          {error && <Notice>{error}</Notice>}
          <div className="flex flex-col gap-6 sm:flex-row">
            <div className="shrink-0">
              <SampleCover colour={colour} name={fandom.name} />
              <p className="mt-2 text-sm text-muted lg:text-base">Preview</p>
            </div>
            <div className="min-w-0 flex-1">
              <p className="text-sm text-muted lg:text-base">Presets</p>
              <div role="group" aria-label="Preset colours" className="mt-2 grid grid-cols-8 gap-2">
                {FANDOM_PRESETS.map((p) => (
                  <button
                    key={p.colour}
                    type="button"
                    aria-label={p.name}
                    aria-pressed={colour === p.colour}
                    onClick={() => setColour(p.colour)}
                    style={{ backgroundColor: p.colour }}
                    className="h-11 w-full rounded-lg border border-fieldEdge aria-pressed:border-moss aria-pressed:outline aria-pressed:outline-2 aria-pressed:outline-offset-2 aria-pressed:outline-moss"
                  />
                ))}
              </div>
              <label className="mt-6 flex flex-col gap-2 text-sm text-muted lg:text-base">
                Another colour
                <span className="flex items-center gap-3">
                  <input
                    type="color"
                    value={colour}
                    onChange={(e) => setColour(e.target.value)}
                    className="h-11 w-16 cursor-pointer rounded-lg border border-fieldEdge bg-field p-1"
                  />
                  <span className="font-mono text-sm text-text">{colour}</span>
                </span>
              </label>
            </div>
          </div>
          <div className="flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
            <button type="button" onClick={onClose} className={btnSecondary}>
              Cancel
            </button>
            <button type="button" disabled={saving} onClick={() => void save()} className={btnPrimary}>
              Save colour
            </button>
          </div>
        </div>
      )}
    </Dialog>
  );
}

function RenameSheet({
  fandom,
  all,
  onClose,
  onSaved,
}: {
  fandom: FandomRow | null;
  all: FandomRow[];
  onClose: () => void;
  onSaved: () => Promise<void>;
}) {
  const [name, setName] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [mergeInto, setMergeInto] = useState<FandomRow | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (fandom) {
      setName(fandom.name);
      setError(null);
    }
  }, [fandom]);

  const clean = name.trim();
  const existing = fandom && clean ? all.find((f) => f.id !== fandom.id && f.name.toLowerCase() === clean.toLowerCase()) : undefined;

  const doRename = async (): Promise<void> => {
    if (!fandom) return;
    setSaving(true);
    setError(null);
    try {
      await api.renameFandom(fandom.id, clean);
      setMergeInto(null);
      await onSaved();
    } catch (e) {
      setError(errorText(e, 'The fandom could not be renamed. Try again.'));
    } finally {
      setSaving(false);
    }
  };

  const submit = () => {
    if (!fandom) return;
    if (!clean) {
      setError('A fandom needs a name.');
      return;
    }
    if (clean === fandom.name) {
      onClose();
      return;
    }
    if (existing) {
      setMergeInto(existing);
      return;
    }
    void doRename();
  };

  return (
    <>
      <Dialog open={fandom !== null && mergeInto === null} onClose={onClose} title="Rename fandom">
        {fandom && (
          <form
            className="flex flex-col gap-6"
            onSubmit={(e) => {
              e.preventDefault();
              submit();
            }}
          >
            {error && <Notice>{error}</Notice>}
            <div className="flex flex-col gap-2">
              <label htmlFor="rename-input" className="text-sm text-muted lg:text-base">
                Name
              </label>
              <input id="rename-input" value={name} onChange={(e) => setName(e.target.value)} className={fieldCls} />
            </div>
            <div className="flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
              <button type="button" onClick={onClose} className={btnSecondary}>
                Cancel
              </button>
              <button type="submit" disabled={saving} className={btnPrimary}>
                Rename
              </button>
            </div>
          </form>
        )}
      </Dialog>
      <ConfirmDialog
        open={mergeInto !== null && fandom !== null}
        title={`Merge into ${mergeInto?.name ?? ''}?`}
        message={`${mergeInto?.name ?? ''} is already there. ${plural(fandom?.fics ?? 0, 'fic', 'fics')} will show under it. You can take ${fandom?.name ?? 'it'} out again later.`}
        confirmLabel="Merge"
        busy={saving}
        onConfirm={() => void doRename()}
        onCancel={() => setMergeInto(null)}
      />
    </>
  );
}

// The groups the person said are not one fandom, kept on this device.
const NOT_ONE = 'fandoms-not-one';
function readNotOne(): string[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(NOT_ONE) ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    return [];
  }
}

export function Fandoms() {
  const { fics, reload } = useLibrary();
  const [rows, setRows] = useState<FandomRow[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [colourFor, setColourFor] = useState<FandomRow | null>(null);
  const [renameFor, setRenameFor] = useState<FandomRow | null>(null);
  const [mergeFrom, setMergeFrom] = useState<FandomGroup | null>(null);
  const [mergedFor, setMergedFor] = useState<number | null>(null);
  const [notOne, setNotOne] = useState<string[]>(readNotOne);
  const offers = useMemo(() => similarFandoms(rows ?? []).filter((g) => !notOne.includes(groupKey(g))), [rows, notOne]);

  const refuse = (g: FandomGroup) => {
    const next = [...notOne, groupKey(g)];
    setNotOne(next);
    try {
      localStorage.setItem(NOT_ONE, JSON.stringify(next));
    } catch {
      // It is asked again next time.
    }
  };

  const load = async () => {
    try {
      setRows(await api.listFandoms());
      setError(null);
    } catch (e) {
      setError(errorText(e, 'The fandoms could not be read. Try again.'));
    }
  };

  // Reloads when the library changes, so the counts stay right.
  useEffect(() => {
    void load();
  }, [fics]);

  const afterChange = async () => {
    setColourFor(null);
    setRenameFor(null);
    setMergeFrom(null);
    await load();
    await reload();
  };

  if (error && rows === null) {
    return (
      <div className="flex flex-col gap-4 pt-6">
        <Notice>{error}</Notice>
        <div>
          <button type="button" onClick={() => void load()} className={btnSecondary}>
            Try again
          </button>
        </div>
      </div>
    );
  }
  if (rows === null) return <Loading label="Loading the fandoms" />;

  return (
    <div>
      <header className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Fandoms</h1>
          <p className="mt-2 text-sm text-muted lg:text-base">{plural(rows.length, 'fandom', 'fandoms')}. Each one's colour is used for its covers.</p>
        </div>
        {rows.length > 1 && (
          <button type="button" onClick={() => setMergeFrom({ name: '', rows: [] })} className={btnSecondary}>
            Merge fandoms
          </button>
        )}
      </header>
      {error && <Notice className="mt-4">{error}</Notice>}
      {offers.length > 0 && (
        <section aria-labelledby="look-alike" className="mt-6">
          <h2 id="look-alike" className="text-base font-medium">
            These look like one fandom
          </h2>
          <ul className="mt-3 flex flex-col gap-3">
            {offers.map((g) => (
              <li key={groupKey(g)} className="flex flex-wrap items-center gap-4 rounded-2xl border border-line bg-surface px-5 py-4">
                <div className="min-w-0 flex-1 basis-60">
                  <p className="text-base font-medium">{g.name}</p>
                  <p className="break-words text-sm text-muted lg:text-base">{g.rows.map((r) => r.name).join(', ')}</p>
                </div>
                <div className="flex gap-2">
                  <button type="button" onClick={() => setMergeFrom(g)} className={btnSecondary}>
                    Merge
                  </button>
                  <button type="button" onClick={() => refuse(g)} className={btnSecondary}>
                    Not one
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}
      {rows.length === 0 ? (
        <p className="mt-8 text-base text-muted">No fandoms yet. They appear when a fic with a fandom is added.</p>
      ) : (
        <ul className="mt-6 divide-y divide-line overflow-hidden rounded-2xl border border-line bg-surface">
          {rows.map((f) => (
            <li key={f.id} className="flex flex-wrap items-center gap-4 px-5 py-3">
              <span style={{ backgroundColor: f.colour }} aria-hidden="true" className="h-11 w-11 shrink-0 rounded-lg border border-fieldEdge" />
              <div className="min-w-0 flex-1 basis-3/5 sm:basis-0">
                <p className="break-words text-base font-medium">{f.name}</p>
                <p className="text-sm text-muted lg:text-base">
                  {plural(f.fics, 'fic', 'fics')}
                  {f.merged.length > 0 && (
                    <>
                      {' · '}
                      <button type="button" onClick={() => setMergedFor(f.id)} className="text-mossLight hover:underline">
                        {plural(f.merged.length, 'fandom')} merged in
                      </button>
                    </>
                  )}
                </p>
              </div>
              <div className="flex gap-2">
                <button type="button" onClick={() => setColourFor(f)} className={btnSecondary}>
                  Change colour
                </button>
                <button type="button" onClick={() => setRenameFor(f)} className={btnSecondary}>
                  Rename
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
      <ColourSheet fandom={colourFor} onClose={() => setColourFor(null)} onSaved={afterChange} />
      <MergeSheet start={mergeFrom} all={rows} onClose={() => setMergeFrom(null)} onSaved={afterChange} />
      <MergedSheet fandom={rows.find((f) => f.id === mergedFor && f.merged.length > 0) ?? null} onClose={() => setMergedFor(null)} onChanged={afterChange} />
      <RenameSheet fandom={renameFor} all={rows} onClose={() => setRenameFor(null)} onSaved={afterChange} />
    </div>
  );
}
