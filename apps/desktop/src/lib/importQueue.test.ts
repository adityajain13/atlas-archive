import { describe, expect, it } from 'vitest';
import { ImportQueue } from './importQueue';

describe('import queue', () => {
  it('hands batches back in the order they arrived', () => {
    const q = new ImportQueue();
    q.push(['a.epub']);
    q.push(['b.epub', 'c.epub']);

    expect(q.size).toBe(2);
    expect(q.next()).toEqual(['a.epub']);
    expect(q.next()).toEqual(['b.epub', 'c.epub']);
    expect(q.next()).toBeUndefined();
    expect(q.size).toBe(0);
  });

  it('keeps no empty batch', () => {
    const q = new ImportQueue();
    q.push([]);
    expect(q.size).toBe(0);
    expect(q.next()).toBeUndefined();
  });

  it('keeps a batch pushed after another was taken', () => {
    const q = new ImportQueue();
    q.push(['first.epub']);
    expect(q.next()).toEqual(['first.epub']);
    q.push(['second.epub']);
    expect(q.next()).toEqual(['second.epub']);
  });

  it('clear drops everything that waits', () => {
    const q = new ImportQueue();
    q.push(['a.epub']);
    q.push(['b.epub']);
    q.clear();
    expect(q.size).toBe(0);
    expect(q.next()).toBeUndefined();
  });
});
