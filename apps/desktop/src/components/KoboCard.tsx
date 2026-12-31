import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../api';
import type { KoboView } from '../api/types';
import { errorText } from '../lib/errors';
import { formatNumber, plural } from '../lib/format';
import { btnSecondary } from './ui';
import { Notice } from './Notice';

// The Kobo, on the PC only. It copies by itself when one is plugged in; this card says what it is doing.
function useKobo(): KoboView | null {
  const [view, setView] = useState<KoboView | null>(null);
  useEffect(() => {
    let off: (() => void) | null = null;
    let disposed = false;
    const load = () => void api.koboState().then(setView).catch(() => {});
    load();
    void api.onKoboChanged(load).then((u) => (disposed ? u() : (off = u)));
    return () => {
      disposed = true;
      off?.();
    };
  }, []);
  return view;
}

export function KoboStatus() {
  const kobo = useKobo();
  if (!kobo || !kobo.running) return null;
  return (
    <Link to="/sync" className="inline-flex min-h-11 items-center rounded-lg px-3 text-sm text-mossLight hover:underline lg:text-base">
      Copying to your Kobo, {formatNumber(kobo.done)} of {formatNumber(kobo.total)}
    </Link>
  );
}

export function KoboCard() {
  const kobo = useKobo();
  const [error, setError] = useState<string | null>(null);
  if (!kobo) return null;

  const act = async (run: () => Promise<void>, problem: string) => {
    setError(null);
    try {
      await run();
    } catch (e) {
      setError(errorText(e, problem));
    }
  };

  let body: string;
  if (kobo.problem) body = kobo.problem;
  else if (kobo.running) body = `Copying to your Kobo, ${formatNumber(kobo.done)} of ${formatNumber(kobo.total)}.`;
  else if (!kobo.connected) body = 'Plug in your Kobo and it fills itself.';
  else if (kobo.last) body = `${plural(kobo.last.written, 'fic', 'fics')} on your Kobo. Eject it before you unplug.`;
  else body = 'Your Kobo is connected. Nothing has been copied yet.';

  return (
    <section aria-labelledby="kobo-card" className="rounded-2xl border border-line bg-surface p-5">
      <h2 id="kobo-card" className="text-lg font-semibold tracking-tight lg:text-xl">
        Kobo
      </h2>
      <p className="mt-2 text-base" aria-live="polite">
        {body}
      </p>
      {kobo.connected && kobo.name && !kobo.running && <p className="mt-1 text-sm text-muted lg:text-base">{kobo.name}</p>}
      {error && <Notice className="mt-3">{error}</Notice>}
      {kobo.running ? (
        <button type="button" onClick={() => void act(api.koboCancel, 'The copy could not be stopped. Try again.')} className={`${btnSecondary} mt-4`}>
          Stop
        </button>
      ) : (
        kobo.connected && (
          <button type="button" onClick={() => void act(api.koboSync, 'The copy could not start. Try again.')} className={`${btnSecondary} mt-4`}>
            Copy now
          </button>
        )
      )}
    </section>
  );
}
