import { useCallback, useMemo, useRef, useState } from 'react';
import { api, fetchPace } from '../../api';
import type { ListedFic } from '../../api/types';
import { REAL_PACE } from '../../lib/fetcher';
import { readOwnList, type ListSite } from '../../lib/ownList';
import type { OwnList } from './types';

const NO_LIST: OwnList = { status: 'idle', need: null, items: [], total: null, others: 0, reason: null, next: null, added: new Set() };
const SITES = ['ao3', 'ffnet'] as const;

// The person's bookmarks and favourites, as far as they were read. The queue says when a list may be read.
export function useOwnLists() {
  const [lists, setLists] = useState<Record<ListSite, OwnList>>({ ao3: NO_LIST, ffnet: NO_LIST });
  const now = useRef(lists);
  const set = useCallback((site: ListSite, fn: (l: OwnList) => OwnList) => {
    now.current = { ...now.current, [site]: fn(now.current[site]) };
    setLists(now.current);
  }, []);

  // The list that waits to be read.
  const waiting = useCallback(() => SITES.find((s) => now.current[s].status === 'waiting'), []);

  // False when it waits or is read already.
  const ask = useCallback(
    (site: ListSite, goOn: boolean): boolean => {
      const { status } = now.current[site];
      if (status === 'waiting' || status === 'reading') return false;
      set(site, (l) => (goOn ? { ...l, status: 'waiting' } : { ...NO_LIST, status: 'waiting', added: l.added }));
      return true;
    },
    [set],
  );

  const giveUp = useCallback((site: ListSite) => set(site, (l) => (l.status === 'waiting' ? { ...l, status: 'stopped' } : l)), [set]);

  const read = useCallback(
    async (site: ListSite, signal: AbortSignal): Promise<void> => {
      const pace = fetchPace();
      set(site, (l) => ({ ...l, status: 'reading', reason: null }));
      const end = await readOwnList(site, now.current[site].next, signal, {
        site: api.site,
        readPage: api.readList,
        pace,
        // The browser mock has no site to be careful with.
        gapMs: pace.pollMs < REAL_PACE.pollMs ? 400 : 8000,
        need: (need) => set(site, (l) => ({ ...l, need })),
        page: (view) =>
          set(site, (l) => {
            const have = new Set(l.items.map((x) => x.key));
            return { ...l, items: [...l.items, ...view.items.filter((x) => !have.has(x.key))], total: view.total ?? l.total, others: l.others + view.others };
          }),
      });
      set(site, (l) => (end.end === 'done' ? { ...l, status: 'done', need: null, next: null } : { ...l, status: 'stopped', need: null, reason: end.reason, next: end.next }));
    },
    [set],
  );

  // Puts chosen fics on the wanted list, which the queue then works through.
  const add = useCallback(
    async (site: ListSite, fics: ListedFic[]) => {
      await api.wantedAdd(fics.map(({ url, title }) => ({ url, title })));
      set(site, (l) => ({ ...l, added: new Set([...l.added, ...fics.map((f) => f.key)]) }));
    },
    [set],
  );

  return useMemo(() => ({ lists, waiting, ask, giveUp, read, add }), [lists, waiting, ask, giveUp, read, add]);
}
