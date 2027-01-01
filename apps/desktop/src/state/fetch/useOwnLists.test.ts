import { act, renderHook } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { api } from '../../api';
import type { ListedFic } from '../../api/types';
import { readOwnList } from '../../lib/ownList';
import { useOwnLists } from './useOwnLists';

vi.mock('../../lib/ownList', () => ({ readOwnList: vi.fn() }));
beforeEach(() => localStorage.clear());

const fic = (n: number, known: ListedFic['known'] = null): ListedFic => ({ key: `ao3-${n}`, url: `https://archiveofourown.org/works/${n}`, title: `Lamp ${n}`, author: 'ila', fandoms: [], pairing: null, words: null, known });

it('adds every new fic as it is found, as read, and goes on after a restart from the page it was at', async () => {
  const add = vi.spyOn(api, 'wantedAdd').mockResolvedValue(1);
  const first = renderHook(() => useOwnLists());
  await act(() => first.result.current.addAll('ao3', true));
  vi.mocked(readOwnList).mockImplementationOnce(async (_k, _from, _s, deps) => {
    await deps.page({ items: [fic(1), fic(2, { fic_id: 5, title: 'Here', removed: false }), fic(3, { fic_id: 6, title: 'Taken out', removed: true })], others: 0, total: 40, next: 'page2' });
    return { end: 'stopped', reason: 'x', next: 'page2' };
  });
  await act(() => first.result.current.read('ao3', new AbortController().signal));
  expect(add.mock.calls).toEqual([[[{ url: fic(1).url, title: 'Lamp 1' }], true]]);

  const second = renderHook(() => useOwnLists());
  expect(second.result.current.whole()).toEqual(['ao3']);
  expect(second.result.current.lists.ao3).toMatchObject({ next: 'page2', all: { read: true }, status: 'stopped' });
  vi.mocked(readOwnList).mockImplementationOnce(async (_k, from, _s, deps) => {
    expect(from).toBe('page2');
    await deps.page({ items: [fic(4)], others: 0, total: 40, next: null });
    return { end: 'done' };
  });
  await act(() => second.result.current.read('ao3', new AbortController().signal));
  expect(add).toHaveBeenCalledTimes(2);
  // All of it is in the queue, so there is nothing left to go on with.
  expect(renderHook(() => useOwnLists()).result.current.whole()).toEqual([]);
});
