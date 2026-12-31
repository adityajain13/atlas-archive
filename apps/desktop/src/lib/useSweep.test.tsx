import { act, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import * as motion from './motion';
import { useSweep } from './useSweep';

// Rows of a page that is 100 tall, two of them in sight at a time.
let keys: string[] = [];
const seen: string[][] = [];
let release: (() => void)[] = [];

beforeEach(() => {
  keys = ['a', 'b', 'c', 'd'];
  seen.length = 0;
  release = [];
  vi.stubGlobal('innerHeight', 100);
  vi.spyOn(motion, 'sweep').mockImplementation((rows, _step, remove) => {
    seen.push(rows.map((r) => r.row.id));
    remove();
    return new Promise((done) => release.push(done));
  });
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function setup() {
  const read = vi.fn();
  const { result } = renderHook(() =>
    useSweep({
      rows: () =>
        new Map(
          keys.map((id, i) => {
            const el = Object.assign(document.createElement('li'), { id });
            el.getBoundingClientRect = () => new DOMRect(0, i * 50, 100, 50);
            return [id, el];
          }),
        ),
      drop: (gone) => (keys = keys.filter((k) => !gone.has(k))),
      read,
    }),
  );
  return { result, read };
}
if (typeof DOMRect === 'undefined') {
  vi.stubGlobal('DOMRect', class { constructor(public x: number, public top: number, public width: number, public height: number) {} get bottom() { return this.top + this.height; } });
}
const going = (all: string[]) => all.map((key) => ({ key, side: 'left' as const }));
const next = () => act(async () => release.shift()?.());

it('goes a screenful at a time, and a reading of the list waits for the end', async () => {
  const { result, read } = setup();
  let end: boolean | null = null;
  await act(async () => void result.current.run(going(['a', 'b', 'c']), () => {}).then((x) => (end = x)));
  expect(result.current.on).toBe(true);
  expect(result.current.holds()).toBe(true);
  await next();
  await next();
  expect(seen).toEqual([['a', 'b'], ['c']]);
  expect([end, keys, result.current.on]).toEqual([true, ['d'], false]);
  expect(read).toHaveBeenCalledTimes(1);
  expect(result.current.holds()).toBe(false);
});

it('a second answer takes what is left of the first at once, and an Undo stops it', async () => {
  const { result } = setup();
  const ends: boolean[] = [];
  await act(async () => void result.current.run(going(['a', 'b', 'c']), () => {}).then((x) => ends.push(x)));
  await act(async () => void result.current.run(going(['d']), () => {}).then((x) => ends.push(x)));
  expect(keys, 'c went without its turn').toEqual([]);
  act(() => result.current.stop());
  expect(result.current.on).toBe(false);
  await next();
  await next();
  expect(ends).toEqual([false, false]);
});
