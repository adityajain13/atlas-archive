import { useCallback, useMemo, useRef, useState } from 'react';
import { api, fetchPace } from '../../api';
import type { ListedFic } from '../../api/types';
import { REAL_PACE } from '../../lib/fetcher';
import { readOwnList, type ListKey } from '../../lib/ownList';
import type { OwnList } from './types';

export const NO_LIST: OwnList = { status: 'idle', name: null, need: null, items: [], total: null, others: 0, reason: null, next: null, added: new Set() };

type Lists = Partial<Record<ListKey, OwnList>>;

// The person's bookmarks and favourites, and the series they opened, as far as they were read. The queue says when a list may be read.
export function useOwnLists() {
  const [lists, setLists] = useState<Lists>({});
  const now = useRef(lists);
  const set = useCallback((key: ListKey, fn: (l: OwnList) => OwnList) => {
    now.current = { ...now.current, [key]: fn(now.current[key] ?? NO_LIST) };
    setLists(now.current);
  }, []);

  // The list that waits to be read.
  const waiting = useCallback(() => (Object.keys(now.current) as ListKey[]).find((k) => now.current[k]?.status === 'waiting'), []);

  // False when it waits or is read already.
  const ask = useCallback(
    (key: ListKey, goOn: boolean): boolean => {
      const { status } = now.current[key] ?? NO_LIST;
      if (status === 'waiting' || status === 'reading') return false;
      set(key, (l) => (goOn ? { ...l, status: 'waiting' } : { ...NO_LIST, status: 'waiting', added: l.added }));
      return true;
    },
    [set],
  );

  const giveUp = useCallback((key: ListKey) => set(key, (l) => (l.status === 'waiting' ? { ...l, status: 'stopped' } : l)), [set]);

  const read = useCallback(
    async (key: ListKey, signal: AbortSignal): Promise<void> => {
      const pace = fetchPace();
      set(key, (l) => ({ ...l, status: 'reading', reason: null }));
      const end = await readOwnList(key, now.current[key]?.next ?? null, signal, {
        site: api.site,
        readPage: api.readList,
        pace,
        // The browser mock has no site to be careful with.
        gapMs: pace.pollMs < REAL_PACE.pollMs ? 400 : 8000,
        need: (need) => set(key, (l) => ({ ...l, need })),
        page: (view) =>
          set(key, (l) => {
            const have = new Set(l.items.map((x) => x.key));
            return { ...l, name: l.name ?? view.name ?? null, items: [...l.items, ...view.items.filter((x) => !have.has(x.key))], total: view.total ?? l.total, others: l.others + view.others };
          }),
      });
      set(key, (l) => (end.end === 'done' ? { ...l, status: 'done', need: null, next: null } : { ...l, status: 'stopped', need: null, reason: end.reason, next: end.next }));
    },
    [set],
  );

  // Puts chosen fics on the wanted list, which the queue then works through.
  const add = useCallback(
    async (key: ListKey, fics: ListedFic[], read: boolean) => {
      await api.wantedAdd(
        fics.map(({ url, title }) => ({ url, title })),
        read,
      );
      set(key, (l) => ({ ...l, added: new Set([...l.added, ...fics.map((f) => f.key)]) }));
    },
    [set],
  );

  return useMemo(() => ({ lists, waiting, ask, giveUp, read, add }), [lists, waiting, ask, giveUp, read, add]);
}
