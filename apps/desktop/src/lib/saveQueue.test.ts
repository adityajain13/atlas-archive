import { beforeEach, expect, it, vi } from 'vitest';

let q: typeof import('./saveQueue');
beforeEach(async () => {
  vi.resetModules();
  q = await import('./saveQueue');
});

function gate() {
  let open = () => {};
  let fail: (e: unknown) => void = () => {};
  const shut = new Promise<void>((r, x) => ((open = r), (fail = x)));
  return { shut, open, fail };
}

it('saves the answers that waited together, in order', async () => {
  const g = gate();
  const each = vi.fn(async (_: number[]) => {});
  const job = (n: number, run = async () => {}) => ({ keys: [`k${n}`], run, together: { kind: 'notes', value: n, run: each } });
  const first = q.save(job(1, () => g.shut));
  const rest = [q.save(job(2)), q.save(job(3))];
  expect(['k1', 'k2', 'k3'].every(q.isSaving)).toBe(true);
  g.open();
  await Promise.all([first, ...rest]);
  expect(each.mock.calls).toEqual([[[2, 3]]]);
  await q.allSaved();
  expect(q.isSaving('k3')).toBe(false);
});

it('goes on after a save that failed, and tells only that one', async () => {
  const bad = q.save({ keys: ['a'], run: async () => Promise.reject(new Error('no')) });
  const good = q.save({ keys: ['b'], run: async () => {} });
  await expect(bad).rejects.toThrow('no');
  await good;
});

it('takes back an answer that has not begun, and not one that has', async () => {
  const g = gate();
  const second = vi.fn(async () => {});
  void q.save({ keys: ['a'], run: () => g.shut });
  void q.save({ keys: ['b'], run: second });
  expect(q.takeBack()).toBe(true);
  expect(q.isSaving('b')).toBe(false);
  expect(q.takeBack()).toBe(false);
  g.open();
  await q.allSaved();
  expect(second).not.toHaveBeenCalled();
});

it('never shows a row that is being saved, nor one from a list read before its save ended', async () => {
  const g = gate();
  let stored = ['a', 'b'];
  const saving = q.save({
    keys: ['a'],
    run: async () => {
      await g.shut;
      stored = ['b'];
    },
  });
  const read = async () => stored;
  expect(await q.readList(read, (k) => k)).toEqual(['b']);
  // The save ends between the read and the use of the list.
  let first = true;
  const list = await q.readList(async () => {
    const old = stored;
    if (first) {
      first = false;
      g.open();
      await saving;
    }
    return old;
  }, (k) => k);
  expect(list).toEqual(['b']);
});

it('keeps the rows that did not change', () => {
  const a = { id: 'a', text: '1' };
  const b = { id: 'b', text: '2' };
  const before = [a, b];
  const key = (i: { id: string }) => i.id;
  expect(q.keepRows(before, [{ ...a }, { ...b }], key)).toBe(before);
  const next = q.keepRows(before, [{ ...a }, { ...b, text: '3' }], key);
  expect(next[0]).toBe(a);
  expect(next[1].text).toBe('3');
});
