import { useEffect, useMemo, useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../api';
import { errorText } from '../lib/errors';
import { plural } from '../lib/format';
import { useLibrary } from '../state/LibraryContext';
import { AllDone } from './AllDone';
import { Notice } from './Notice';
import { PillInput, withTyped } from './PillInput';
import { btnLinkText, btnPrimary } from './ui';

const PAGE = 100;

// The ticks stay when a fic is opened to look at it and the person comes back.
let ticked = new Set<number>();

// The fics with no fandom: tick some, choose the fandom, and they are done together.
export function NoFandomReview({ ficId, onLeft }: { ficId: number | undefined; onLeft: (tab: 'fandoms', n: number) => void }) {
  const { fics, reload } = useLibrary();
  const [picked, setPicked] = useState(ticked);
  useEffect(() => {
    ticked = picked;
  }, [picked]);
  const [values, setValues] = useState<string[]>([]);
  const [text, setText] = useState('');
  const [left, setLeft] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [shown, setShown] = useState(PAGE);

  const rows = useMemo(() => (fics ?? []).filter((f) => !f.removed && f.fandoms.length === 0 && (ficId === undefined || f.id === ficId)), [fics, ficId]);
  const known = useMemo(() => [...new Set((fics ?? []).flatMap((f) => f.fandoms.map((x) => x.name)))].sort((a, b) => a.localeCompare(b)), [fics]);
  useEffect(() => onLeft('fandoms', rows.length), [rows.length, onLeft]);
  // One fic alone needs no tick.
  const chosen = rows.length === 1 ? rows : rows.filter((f) => picked.has(f.id));
  const fandoms = withTyped(values, text);

  const save = async () => {
    setError(null);
    try {
      for (const [i, f] of chosen.entries()) {
        setLeft(chosen.length - i);
        await api.updateFic(f.id, { fandoms });
      }
      setPicked(new Set());
      setValues([]);
      setText('');
    } catch (e) {
      setError(errorText(e, 'The fandom could not be saved. Try again.'));
    } finally {
      setLeft(0);
      await reload();
    }
  };

  if (rows.length === 0) return <AllDone title="Every fic has a fandom." />;

  return (
    <div className="mt-6 flex flex-col gap-6">
      {error && <Notice>{error}</Notice>}
      <p className="text-base text-muted">
        {plural(rows.length, 'fic has', 'fics have')} no fandom. {rows.length > 1 ? 'Tick the ones that go together and choose their fandom.' : 'Choose one for it.'}
      </p>
      <form
        className="flex flex-col gap-4 rounded-2xl border border-line bg-surface p-5"
        onSubmit={(e) => {
          e.preventDefault();
          if (chosen.length > 0 && fandoms.length > 0 && left === 0) void save();
        }}
      >
        <PillInput id="no-fandom" label="Fandom" one="fandom" values={values} onChange={setValues} text={text} onText={setText} known={known} />
        <div>
          <button type="submit" disabled={chosen.length === 0 || fandoms.length === 0 || left > 0} className={btnPrimary}>
            {left > 0 ? `Saving, ${left} to go` : chosen.length === 0 ? 'Save' : `Save for ${plural(chosen.length, 'fic')}`}
          </button>
        </div>
      </form>
      <div>
        {rows.length > 1 && (
          <button type="button" onClick={() => setPicked(picked.size >= rows.length ? new Set() : new Set(rows.map((f) => f.id)))} className={btnLinkText}>
            {picked.size >= rows.length ? 'Tick none' : 'Tick all'}
          </button>
        )}
        <ul className="divide-y divide-line overflow-hidden rounded-2xl border border-line bg-surface">
          {rows.slice(0, shown).map((f) => (
            <li key={f.id} className="relative flex items-center pr-5 hover:bg-line/40">
              {/* The box alone ticks. It lies above the link, which covers the rest of the row. */}
              {rows.length > 1 && (
                <label className="relative z-10 flex h-11 w-11 shrink-0 cursor-pointer items-center justify-center ml-2">
                  <input
                    type="checkbox"
                    aria-label={`Tick ${f.title}`}
                    className="atlas-check shrink-0"
                    checked={picked.has(f.id)}
                    onChange={() =>
                      setPicked((old) => {
                        const next = new Set(old);
                        if (!next.delete(f.id)) next.add(f.id);
                        return next;
                      })
                    }
                  />
                </label>
              )}
              <Link to={`/fic/${f.id}`} aria-label={`Open ${f.title}`} className={`flex min-h-14 min-w-0 flex-1 items-center gap-4 py-3 after:absolute after:inset-0 ${rows.length > 1 ? 'pl-2' : 'pl-5'}`}>
                <span className="min-w-0 flex-1">
                  <span className="block break-words font-medium">{f.title}</span>
                  <span className="block break-words text-sm text-muted lg:text-base">{f.author}</span>
                </span>
                <span aria-hidden="true" className="shrink-0 text-mossLight">
                  Open
                </span>
              </Link>
            </li>
          ))}
        </ul>
        {rows.length > shown && (
          <button type="button" onClick={() => setShown((n) => n + PAGE)} className={`${btnLinkText} mt-2`}>
            Show more
          </button>
        )}
      </div>
    </div>
  );
}
