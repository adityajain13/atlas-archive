import { useDeferredValue, useEffect, useMemo, useRef, useState } from 'react';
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
import type { ListKey, ListNeed } from '../lib/ownList';
import { rowPick, usePicks } from '../lib/usePicks';
import { useWindowRange } from '../lib/useWindowRange';
import { useFetch } from '../state/FetchContext';
import { NO_LIST } from '../state/fetch/useOwnLists';
import { useImport } from '../state/ImportContext';
import { NotFound } from './NotFound';

const ROW = 68;

interface Text {
  title: string;
  site: string;
  what: string; // "your bookmarks"
  one: string;
  many: string;
  button: string;
}
const TEXT: Record<'ao3' | 'ffnet' | 'series', Text> = {
  ao3: { title: 'AO3 bookmarks', site: 'AO3', what: 'your bookmarks', one: 'bookmark', many: 'bookmarks', button: 'Get my bookmarks' },
  ffnet: { title: 'FF.net favourites', site: 'FF.net', what: 'your favourites', one: 'favourite', many: 'favourites', button: 'Get my favourites' },
  series: { title: 'Series', site: 'AO3', what: 'the series', one: 'part', many: 'parts', button: 'Get the series' },
};
const textOf = (key: ListKey) => TEXT[key === 'ao3' || key === 'ffnet' ? key : 'series'];

function needText(need: ListNeed, key: ListKey): string {
  const name = textOf(key).site;
  if (need === 'sign_in') return `Sign in to ${name} in the window that opened.${key === 'ffnet' ? ' Use your email and password: the Google and Facebook buttons do not work in it.' : key === 'ao3' ? '' : ' This series is only for people with an account.'}`;
  if (need === 'check') return `${name} wants to see a person. Do its check in the window that opened.`;
  if (key === 'ao3') return 'Open your bookmarks in the window that opened. The app goes on from there.';
  return key === 'ffnet' ? 'Open your own profile in the window that opened. The app reads the favourites from it.' : 'Open the series in the window that opened. The app goes on from there.';
}

export function OwnListPage() {
  const { list = '' } = useParams();
  return list === 'ao3' || list === 'ffnet' || /^series-\d+$/.test(list) ? <OwnList key={list} name={list as ListKey} /> : <NotFound />;
}

// A list of fics on a site: the person's bookmarks or favourites, or a series. It is read, and then they choose the fics to
// add. The ones in the library are left out.
function OwnList({ name }: { name: ListKey }) {
  const { lists, readList, stopList, addListed, addAll, stopAll, showSite } = useFetch();
  const { openSheet } = useImport();
  const list = lists[name] ?? NO_LIST;
  const text = textOf(name);
  const series = text === TEXT.series;
  const [q, setQ] = useState('');
  const deferredQ = useDeferredValue(q);
  const [fandoms, setFandoms] = useState<string[]>([]);
  const [lengths, setLengths] = useState<LengthBucket[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [read, setRead] = useState(false);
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
  // A series was asked for by its link, so its page needs no first press, and every part is chosen as it comes in.
  useEffect(() => {
    if (series && list.status === 'idle') readList(name);
  }, [series, list.status, readList, name]);
  const seen = useRef(new Set<string>());
  useEffect(() => {
    if (!series) return;
    const came = fresh.filter((x) => !seen.current.has(x.key)).map((x) => x.key);
    if (came.length === 0) return;
    came.forEach((k) => seen.current.add(k));
    set([...picked, ...came]);
  }, [series, fresh, picked, set]);
  const chosen = fresh.filter((x) => picked.has(x.key));
  const [first, last] = useWindowRange(rows.length, ROW, listRef);
  const allShown = rows.length > 0 && rows.every((r) => picked.has(r.key));

  const add = async () => {
    setSaving(true);
    setError(null);
    try {
      await addListed(name, chosen, read);
      clear();
    } catch (e) {
      setError(errorText(e, 'The fics could not be added. Try again.'));
    } finally {
      setSaving(false);
    }
  };

  const all = async () => {
    setError(null);
    try {
      await addAll(name, read);
      clear();
    } catch (e) {
      setError(errorText(e, 'The fics could not be added. Try again.'));
    }
  };
  const readBox = (
    <label className="flex min-h-11 cursor-pointer items-center gap-3 px-2 text-base">
      <input type="checkbox" checked={read} onChange={(e) => setRead(e.target.checked)} className="atlas-check" />
      I have read these
    </label>
  );

  const running = list.status === 'waiting' || list.status === 'reading';
  const got = list.items.length + list.others;
  // The filled button is the next thing to do: get the list, and then add from it.
  const picking = fresh.length > 0 && !list.all;

  return (
    <div className="flex flex-col gap-6">
      <header className="flex flex-wrap items-center justify-between gap-4">
        <h1 className="text-4xl font-semibold tracking-tight [overflow-wrap:anywhere] lg:text-5xl">{list.name ?? text.title}</h1>
        <div className="flex flex-wrap items-center gap-3">
          {running ? (
            <>
              {list.status === 'reading' && !list.need && (
                <button type="button" onClick={showSite} className={btnSecondary}>
                  Show the window
                </button>
              )}
              <button type="button" onClick={() => stopList(name)} className={btnSecondary}>
                Stop
              </button>
            </>
          ) : (
            <>
              {list.status === 'stopped' && got > 0 && list.next && (
                <button type="button" onClick={() => readList(name, true)} className={btnSecondary}>
                  Go on
                </button>
              )}
              {list.status !== 'idle' && (
                <button type="button" onClick={() => readList(name)} className={btnSecondary}>
                  Get the list again
                </button>
              )}
            </>
          )}
        </div>
      </header>

      {list.status === 'idle' && !series && (
        <div className="flex max-w-2xl flex-col items-start gap-4 rounded-2xl border border-line bg-surface p-6">
          <p className="text-base">
            {text.site} opens in a window, and you sign in there. The app never sees your password. Then it reads your {text.many}, one page at a time, and you choose which fics to add.
          </p>
          <div className="flex flex-wrap items-center gap-3">
            <button type="button" onClick={() => readList(name)} className={btnPrimary}>
              {text.button}
            </button>
            <button type="button" onClick={() => void all()} className={btnSecondary}>
              Add all of them
            </button>
            {readBox}
          </div>
        </div>
      )}

      {list.need && (
        <div role="status" className="flex max-w-3xl flex-wrap items-center justify-between gap-4 rounded-2xl border border-mossEdge bg-surface p-4">
          <p className="min-w-[16rem] flex-1 text-base">{needText(list.need, name)}</p>
          <button type="button" onClick={showSite} className={btnSecondary}>
            Show the window
          </button>
        </div>
      )}
      {list.reason && !running && <Notice>{list.all ? list.reason.replace('Go on in an hour.', 'It goes on by itself in an hour, and slower.') : list.reason}</Notice>}
      {error && <Notice>{error}</Notice>}

      {list.status !== 'idle' && (
        <div className="flex flex-col gap-2 text-sm text-muted lg:text-base" aria-live="polite">
          {running && !list.need && (
            <p>
              {list.status === 'waiting' ? 'Waiting for the other list to end' : got === 0 ? `Opening ${text.site}` : list.total ? `Reading ${text.what}, ${formatNumber(Math.min(got, list.total))} of ${formatNumber(list.total)}` : `Reading ${text.what}, ${formatNumber(got)} so far`}
            </p>
          )}
          {got > 0 && (
            <p>
              {list.all ? `${plural(got, 'fic', 'fics')} found` : `${plural(fresh.length, 'fic', 'fics')} to choose from`}
              {here > 0 && `, ${formatNumber(here)} already in your library`}
              {list.others > 0 && `, ${formatNumber(list.others)} ${list.others === 1 ? 'is' : 'are'} ${series ? 'not to be had' : 'a series or gone'}`}.
            </p>
          )}
          {list.status === 'done' && got === 0 && <p>{series ? 'There is nothing in this series.' : `There are no ${text.many} on this account.`}</p>}
        </div>
      )}
      {list.all && list.status !== 'done' && (
        <div className="flex max-w-3xl flex-wrap items-center justify-between gap-4 rounded-2xl border border-mossEdge bg-surface p-4">
          <p className="min-w-[16rem] flex-1 text-base">
            Every fic is added as it is found{list.all.read ? ', as Read' : ''}. {running ? 'You can leave this page: it goes on at its own speed while the app is open, and after a restart.' : 'It goes on by itself in a while.'}
          </p>
          <button type="button" onClick={() => stopAll(name)} className={btnSecondary}>
            Choose them myself
          </button>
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
            <span className="sm:ml-auto">{readBox}</span>
            {!series && (
              <button type="button" onClick={() => void all()} className={btnSecondary}>
                {list.status === 'done' ? `Add all ${formatNumber(fresh.length)}` : 'Add all of them'}
              </button>
            )}
            <button type="button" disabled={chosen.length === 0 || saving} onClick={() => void add()} className={btnPrimary}>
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
              <ul ref={listRef} aria-label={list.name ?? text.title} style={{ paddingTop: first * ROW, paddingBottom: Math.max(0, rows.length - last) * ROW }}>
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
