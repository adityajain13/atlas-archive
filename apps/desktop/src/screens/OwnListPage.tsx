import { useDeferredValue, useMemo, useRef, useState } from 'react';
import { useParams } from 'react-router-dom';
import type { ListedFic } from '../api/types';
import { Check } from '../components/Check';
import { Notice } from '../components/Notice';
import { ManyPicker } from '../components/Picker';
import { btnLinkText, btnPrimary, btnSecondary } from '../components/ui';
import { errorText } from '../lib/errors';
import { lengthBucket, LENGTHS, type LengthBucket } from '../lib/filters';
import { fold } from '../lib/fold';
import { formatNumber, plural } from '../lib/format';
import type { ListNeed, ListSite } from '../lib/ownList';
import { rowPick, usePicks } from '../lib/usePicks';
import { useWindowRange } from '../lib/useWindowRange';
import { useFetch } from '../state/FetchContext';
import { useImport } from '../state/ImportContext';
import { NotFound } from './NotFound';

const ROW = 68;

const TEXT: Record<ListSite, { title: string; site: string; one: string; many: string }> = {
  ao3: { title: 'AO3 bookmarks', site: 'AO3', one: 'bookmark', many: 'bookmarks' },
  ffnet: { title: 'FF.net favourites', site: 'FF.net', one: 'favourite', many: 'favourites' },
};

function needText(need: ListNeed, site: ListSite): string {
  const name = TEXT[site].site;
  if (need === 'sign_in') return `Sign in to ${name} in the window that opened.${site === 'ffnet' ? ' Use your email and password: the Google and Facebook buttons do not work in it.' : ''}`;
  if (need === 'check') return `${name} wants to see a person. Do its check in the window that opened.`;
  return site === 'ao3' ? 'Open your bookmarks in the window that opened. The app goes on from there.' : 'Open your own profile in the window that opened. The app reads the favourites from it.';
}

export function OwnListPage() {
  const { site } = useParams();
  return site === 'ao3' || site === 'ffnet' ? <OwnList key={site} site={site} /> : <NotFound />;
}

// The person's bookmarks or favourites: get the list, then choose the fics to add. The ones in the library are left out.
function OwnList({ site }: { site: ListSite }) {
  const { lists, readList, stopList, addListed, showSite } = useFetch();
  const { openSheet } = useImport();
  const list = lists[site];
  const text = TEXT[site];
  const [q, setQ] = useState('');
  const deferredQ = useDeferredValue(q);
  const [fandoms, setFandoms] = useState<string[]>([]);
  const [lengths, setLengths] = useState<LengthBucket[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const listRef = useRef<HTMLUListElement>(null);

  const fresh = useMemo(() => list.items.filter((x) => (!x.known || x.known.removed) && !list.added.has(x.key)), [list.items, list.added]);
  const here = list.items.filter((x) => x.known && !x.known.removed && !list.added.has(x.key)).length;
  const fandomChoices = useMemo(
    () => [...new Set(fresh.flatMap((x) => x.fandoms))].sort((a, b) => a.localeCompare(b, 'en', { sensitivity: 'base' })).map((f) => ({ value: f, label: f })),
    [fresh],
  );
  const rows = useMemo(() => {
    const words = fold(deferredQ).split(/\s+/).filter(Boolean);
    return fresh.filter((x) => {
      if (fandoms.length > 0 && !x.fandoms.some((f) => fandoms.includes(f))) return false;
      if (lengths.length > 0 && (x.words === null || !lengths.includes(lengthBucket(x.words)))) return false;
      const all = fold([x.title, x.author, x.pairing ?? '', ...x.fandoms].join(' '));
      return words.every((w) => all.includes(w));
    });
  }, [fresh, deferredQ, fandoms, lengths]);
  const { picked, pick, clear, set } = usePicks<string>(() => rows.map((r) => r.key));
  const chosen = fresh.filter((x) => picked.has(x.key));
  const [first, last] = useWindowRange(rows.length, ROW, listRef);
  const allShown = rows.length > 0 && rows.every((r) => picked.has(r.key));

  const add = async () => {
    setSaving(true);
    setError(null);
    try {
      await addListed(site, chosen);
      clear();
    } catch (e) {
      setError(errorText(e, 'The fics could not be added. Try again.'));
    } finally {
      setSaving(false);
    }
  };

  const running = list.status === 'waiting' || list.status === 'reading';
  const got = list.items.length + list.others;
  // The filled button is the next thing to do: get the list, and then add from it.
  const picking = fresh.length > 0;

  return (
    <div className="flex flex-col gap-6">
      <header className="flex flex-wrap items-center justify-between gap-4">
        <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">{text.title}</h1>
        <div className="flex flex-wrap items-center gap-3">
          {running ? (
            <button type="button" onClick={() => stopList(site)} className={btnSecondary}>
              Stop
            </button>
          ) : (
            <>
              {list.status === 'stopped' && got > 0 && list.next && (
                <button type="button" onClick={() => readList(site, true)} className={btnSecondary}>
                  Go on
                </button>
              )}
              {list.status !== 'idle' && (
                <button type="button" onClick={() => readList(site)} className={btnSecondary}>
                  Get the list again
                </button>
              )}
            </>
          )}
        </div>
      </header>

      {list.status === 'idle' && (
        <div className="flex max-w-2xl flex-col items-start gap-4 rounded-2xl border border-line bg-surface p-6">
          <p className="text-base">
            {text.site} opens in a window, and you sign in there. The app never sees your password. Then it reads your {text.many}, one page at a time, and you choose which fics to add.
          </p>
          <button type="button" onClick={() => readList(site)} className={btnPrimary}>
            Get my {text.many}
          </button>
        </div>
      )}

      {list.need && (
        <div role="status" className="flex max-w-3xl flex-wrap items-center justify-between gap-4 rounded-2xl border border-mossEdge bg-surface p-4">
          <p className="min-w-[16rem] flex-1 text-base">{needText(list.need, site)}</p>
          <button type="button" onClick={showSite} className={btnSecondary}>
            Show the window
          </button>
        </div>
      )}
      {list.reason && !running && <Notice>{list.reason}</Notice>}
      {error && <Notice>{error}</Notice>}

      {list.status !== 'idle' && (
        <div className="flex flex-col gap-2 text-sm text-muted lg:text-base" aria-live="polite">
          {running && !list.need && (
            <p>
              {got === 0 ? `Opening ${text.site}` : list.total ? `Reading your ${text.many}, ${formatNumber(Math.min(got, list.total))} of ${formatNumber(list.total)}` : `Reading your ${text.many}, ${formatNumber(got)} so far`}
            </p>
          )}
          {got > 0 && (
            <p>
              {plural(fresh.length, 'fic', 'fics')} to choose from
              {here > 0 && `, ${formatNumber(here)} already in your library`}
              {list.others > 0 && `, ${formatNumber(list.others)} ${list.others === 1 ? 'is' : 'are'} a series or gone`}.
            </p>
          )}
          {list.status === 'done' && got === 0 && <p>There are no {text.many} on this account.</p>}
        </div>
      )}
      {list.added.size > 0 && (
        <p className="flex flex-wrap items-center gap-x-4 text-sm text-mossLight lg:text-base">
          {plural(list.added.size, 'fic', 'fics')} added to the queue. They come in one by one.
          <button type="button" onClick={openSheet} className={`${btnLinkText} underline`}>
            See how it goes
          </button>
        </p>
      )}

      {picking && (
        <>
          <div className="sticky top-[61px] z-20 -mx-6 flex flex-wrap items-center gap-2 bg-ink px-6 py-3 lg:-mx-10 lg:px-10">
            <input
              type="search"
              aria-label="Search the list"
              value={q}
              onChange={(e) => setQ(e.target.value)}
              placeholder="Search title, author, fandom"
              className="h-11 w-full rounded-lg border border-fieldEdge bg-field px-3 text-base text-text placeholder:text-faint focus:border-moss focus:outline-none sm:w-72"
            />
            {fandomChoices.length > 1 && <ManyPicker label="Fandom" any="All fandoms" many="fandoms" values={fandoms} onChange={setFandoms} choices={fandomChoices} className="!max-w-[14rem]" />}
            {fresh.some((x) => x.words !== null) && <ManyPicker label="Length" any="Any length" many="lengths" values={lengths} onChange={setLengths} choices={LENGTHS} />}
            <button type="button" disabled={chosen.length === 0 || saving} onClick={() => void add()} className={`${btnPrimary} sm:ml-auto`}>
              {chosen.length === 0 ? 'Add fics' : `Add ${plural(chosen.length, 'fic', 'fics')}`}
            </button>
          </div>
          {rows.length === 0 ? (
            <p className="rounded-2xl border border-line bg-surface p-6 text-center text-base">Nothing matches.</p>
          ) : (
            <div className="overflow-hidden rounded-2xl border border-line bg-surface">
              <div className="flex items-center gap-2 border-b border-line px-2 text-sm text-muted">
                <Check label="Select all shown" checked={allShown} onChange={() => set(allShown ? [...picked].filter((k) => !rows.some((r) => r.key === k)) : [...picked, ...rows.map((r) => r.key)])} />
                {allShown ? `All ${formatNumber(rows.length)} selected` : `Select all ${formatNumber(rows.length)}`}
              </div>
              <ul ref={listRef} aria-label={text.title} style={{ paddingTop: first * ROW, paddingBottom: Math.max(0, rows.length - last) * ROW }}>
                {rows.slice(first, last).map((x) => (
                  <Row key={x.key} fic={x} on={picked.has(x.key)} pick={pick} />
                ))}
              </ul>
            </div>
          )}
        </>
      )}
    </div>
  );
}

function Row({ fic, on, pick }: { fic: ListedFic; on: boolean; pick: (key: string, run?: boolean) => void }) {
  return (
    <li
      style={{ height: ROW }}
      {...rowPick((run) => pick(fic.key, run))}
      className={`flex cursor-pointer items-center gap-2 border-b border-line px-2 last:border-b-0 hover:bg-lineSoft ${on ? 'bg-lineSoft' : ''}`}
    >
      <Check label={`Select ${fic.title}`} checked={on} onChange={() => pick(fic.key)} />
      <div className="min-w-0 flex-1">
        <p className="truncate text-base font-medium">{fic.title}</p>
        <p className="truncate text-sm text-muted">
          {[fic.author, fic.fandoms.join(' / '), fic.pairing].filter(Boolean).join(' · ')}
          {fic.known?.removed && ' · You removed this one'}
        </p>
      </div>
      {fic.words !== null && <span className="shrink-0 px-2 text-sm tabular-nums text-muted">{formatNumber(fic.words)}</span>}
    </li>
  );
}
