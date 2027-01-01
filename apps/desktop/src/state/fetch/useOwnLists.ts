import { useCallback, useMemo, useRef, useState } from 'react';
import { api, fetchPace } from '../../api';
import type { ListedFic } from '../../api/types';
import { REAL_PACE } from '../../lib/fetcher';
import { recall, remember } from '../../lib/remember';
import { readOwnList, type ListKey } from '../../lib/ownList';
import type { OwnList } from './types';

export const NO_LIST: OwnList = { status: 'idle', name: null, need: null, items: [], total: null, others: 0, all: null, reason: null, next: null, added: new Set() };

type Lists = Partial<Record<ListKey, OwnList>>;

// The lists that are added whole, and where each goes on. Kept on this device, as a long list takes longer than a day at
// the PC may.
const KEPT = 'atlas-lists-all';
type Kept = Partial<Record<ListKey, { read: boolean; next: string | null }>>;
const isKept = (v: unknown): v is Kept => typeof v === 'object' && v !== null && !Array.isArray(v);
function keep(key: ListKey, what: { read: boolean; next: string | null } | null): void {
  const { [key]: _gone, ...rest } = recall<Kept>(KEPT, {}, isKept);
  remember(KEPT, what ? { ...rest, [key]: what } : rest);
}
// Not one that is here, nor one the person took out of the library.
const isNew = (l: OwnList) => (x: ListedFic) => !x.known && !l.added.has(x.key);

// The person's bookmarks and favourites, and the series they opened, as far as they were read. The queue says when a list may be read.
export function useOwnLists() {
  const [lists, setLists] = useState<Lists>(() =>
    Object.fromEntries(Object.entries(recall<Kept>(KEPT, {}, isKept)).flatMap(([key, k]) => (k ? [[key, { ...NO_LIST, status: 'stopped', next: k.next, all: { read: k.read } } satisfies OwnList]] : []))),
  );
  const now = useRef(lists);
  const set = useCallback((key: ListKey, fn: (l: OwnList) => OwnList) => {
    now.current = { ...now.current, [key]: fn(now.current[key] ?? NO_LIST) };
    setLists(now.current);
  }, []);

  // The list that waits to be read.
  const waiting = useCallback(() => (Object.keys(now.current) as ListKey[]).find((k) => now.current[k]?.status === 'waiting'), []);

  const one = useCallback((key: ListKey) => now.current[key] ?? NO_LIST, []);
  const whole = useCallback(() => (Object.keys(now.current) as ListKey[]).filter((k) => now.current[k]?.all && now.current[k]?.status === 'stopped'), []);

  // False when it waits or is read already.
  const ask = useCallback(
    (key: ListKey, goOn: boolean): boolean => {
      const { status } = now.current[key] ?? NO_LIST;
      if (status === 'waiting' || status === 'reading') return false;
      set(key, (l) => (goOn ? { ...l, status: 'waiting' } : { ...NO_LIST, status: 'waiting', added: l.added, all: l.all }));
      return true;
    },
    [set],
  );

  const giveUp = useCallback((key: ListKey) => set(key, (l) => (l.status === 'waiting' ? { ...l, status: 'stopped' } : l)), [set]);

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

  const addNew = useCallback(
    async (key: ListKey) => {
      const l = now.current[key];
      const fresh = l?.all ? l.items.filter(isNew(l)) : [];
      if (l?.all && fresh.length > 0) await add(key, fresh, l.all.read);
    },
    [add],
  );
  const addAll = useCallback(
    async (key: ListKey, asRead: boolean) => {
      set(key, (l) => ({ ...l, all: { read: asRead } }));
      const l = now.current[key];
      if (l?.status !== 'done') keep(key, { read: asRead, next: l?.next ?? null });
      await addNew(key);
    },
    [set, addNew],
  );
  const stopAll = useCallback(
    (key: ListKey) => {
      keep(key, null);
      set(key, (l) => ({ ...l, all: null }));
    },
    [set],
  );

  const read = useCallback(
    async (key: ListKey, signal: AbortSignal): Promise<void> => {
      const pace = fetchPace();
      set(key, (l) => ({ ...l, status: 'reading', reason: null }));
      const end = await readOwnList(key, now.current[key]?.next ?? null, signal, {
        site: api.site,
        readPage: api.readList,
        pace,
        // The browser mock has no site to be careful with. Nobody waits in front of a list that is added whole.
        gapMs: pace.pollMs < REAL_PACE.pollMs ? 400 : now.current[key]?.all ? 15_000 : 8000,
        need: (need) => set(key, (l) => ({ ...l, need })),
        page: async (view) => {
          set(key, (l) => {
            const have = new Set(l.items.map((x) => x.key));
            return { ...l, name: l.name ?? view.name ?? null, items: [...l.items, ...view.items.filter((x) => !have.has(x.key))], total: view.total ?? l.total, others: l.others + view.others, next: view.next };
          });
          await addNew(key);
          const all = now.current[key]?.all;
          if (all) keep(key, view.next ? { ...all, next: view.next } : null);
        },
      });
      set(key, (l) => (end.end === 'done' ? { ...l, status: 'done', need: null, next: null } : { ...l, status: 'stopped', need: null, reason: end.reason, next: end.next }));
    },
    [set, addNew],
  );

  return useMemo(() => ({ lists, now: one, whole, waiting, ask, giveUp, read, add, addAll, stopAll }), [lists, one, whole, waiting, ask, giveUp, read, add, addAll, stopAll]);
}
