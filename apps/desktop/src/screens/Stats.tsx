import { useMemo } from 'react';
import { Link } from 'react-router-dom';
import { Cover } from '../components/Cover';
import { Loading } from '../components/Loading';
import { SettingsBack } from '../components/SettingsBack';
import { formatNumber, plural } from '../lib/format';
import { lifetime, novels, type Count } from '../lib/stats';
import { useLibrary } from '../state/LibraryContext';

const TOP = 5;

function Figure({ value, label }: { value: string; label: string }) {
  return (
    <div className="rounded-2xl border border-line bg-surface p-5">
      <p className="text-3xl font-semibold tabular-nums tracking-tight lg:text-4xl">{value}</p>
      <p className="mt-1 text-sm text-muted lg:text-base">{label}</p>
    </div>
  );
}

// The first few by number of fics, each with a bar against the first one.
function Top({ title, rows }: { title: string; rows: Count[] }) {
  if (rows.length === 0) return null;
  const most = rows[0].fics;
  return (
    <section>
      <h2 className="text-lg font-semibold tracking-tight lg:text-xl">{title}</h2>
      <ol className="mt-3 flex flex-col gap-3">
        {rows.slice(0, TOP).map((r) => (
          <li key={r.name}>
            <div className="flex items-baseline justify-between gap-4">
              <span className="min-w-0 truncate text-base" title={r.name}>
                {r.name}
              </span>
              <span className="shrink-0 text-sm tabular-nums text-muted">{plural(r.fics, 'fic', 'fics')}</span>
            </div>
            <div aria-hidden="true" className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-field">
              <div className="stat-bar h-full origin-left rounded-full bg-moss" style={{ width: `${(r.fics / most) * 100}%` }} />
            </div>
          </li>
        ))}
      </ol>
    </section>
  );
}

// Everything the person has read, once each and with no dates: many were read long before they came into the app.
export function Stats() {
  const { fics } = useLibrary();
  const s = useMemo(() => lifetime(fics ?? []), [fics]);
  if (!fics) return <Loading label="Counting" />;
  const books = novels(s.words);
  return (
    <div className="flex flex-col gap-10 lg:max-w-5xl">
      <header>
        <SettingsBack />
        <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Everything you have read</h1>
        <p className="mt-2 text-sm text-muted lg:text-base">Every fic marked Read, counted once.</p>
      </header>
      {s.fics === 0 ? (
        <p className="rounded-2xl border border-line bg-surface p-6 text-base">Nothing is marked Read yet. Fics you read before can be added as Read, in Add fics.</p>
      ) : (
        <>
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 max-sm:[&>:first-child]:col-span-2">
            <Figure value={formatNumber(s.words)} label={books > 1 ? `words, about ${formatNumber(books)} novels` : 'words'} />
            <Figure value={formatNumber(s.fics)} label={s.fics === 1 ? 'fic' : 'fics'} />
            <Figure value={formatNumber(s.chapters)} label={s.chapters === 1 ? 'chapter' : 'chapters'} />
          </div>
          <div className="grid gap-10 md:grid-cols-3 md:gap-8">
            <Top title="Fandoms" rows={s.fandoms} />
            <Top title="Pairings" rows={s.pairings} />
            <Top title="Authors" rows={s.authors} />
          </div>
          <section>
            <h2 className="text-lg font-semibold tracking-tight lg:text-xl">Longest</h2>
            <ol className="mt-4 grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-5">
              {s.longest.map((f) => (
                <li key={f.id}>
                  <Link to={`/fic/${f.id}`} className="block rounded-lg focus-visible:outline-offset-4">
                    <Cover fic={{ ...f, progress: null }} />
                    <span className="mt-2 block text-sm tabular-nums text-muted">{plural(f.words, 'word', 'words')}</span>
                  </Link>
                </li>
              ))}
            </ol>
          </section>
        </>
      )}
    </div>
  );
}
