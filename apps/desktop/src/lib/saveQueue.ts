import { useSyncExternalStore } from 'react';

// The review answers on their way to the library. Saving one builds its whole fic again, which takes a second or two, so
// the row leaves the list at once and the answer is saved behind it, in order.

export interface Job<T = unknown> {
  // The rows it takes off the lists. They stay off, whatever a list read meanwhile says.
  keys: string[];
  run: () => Promise<unknown>;
  // Jobs of one kind that wait next to each other are saved together with this.
  together?: { kind: string; value: T; run: (values: T[]) => Promise<unknown> };
}

let waiting: { job: Job; done: () => void; fail: (e: unknown) => void }[] = [];
let running: Job[] = [];
// Goes up when a save ends. A list whose reading began before that is old, and is read again.
let ended = 0;
let idle: Promise<void> = Promise.resolve();
const listeners = new Set<() => void>();
const tell = () => listeners.forEach((l) => l());

async function work() {
  while (waiting.length > 0) {
    const first = waiting[0];
    const kind = first.job.together?.kind;
    let n = 1;
    if (kind) while (n < waiting.length && waiting[n].job.together?.kind === kind) n += 1;
    const batch = waiting.slice(0, n);
    waiting = waiting.slice(n);
    running = batch.map((b) => b.job);
    tell();
    try {
      if (n > 1 && first.job.together) await first.job.together.run(batch.map((b) => b.job.together?.value));
      else await first.job.run();
      ended += 1;
      running = [];
      batch.forEach((b) => b.done());
    } catch (e) {
      ended += 1;
      running = [];
      batch.forEach((b) => b.fail(e));
    }
    tell();
  }
}

// Resolves when the job is saved, and rejects when it could not be.
export function save<T>(job: Job<T>): Promise<void> {
  const start = waiting.length === 0 && running.length === 0;
  const saved = new Promise<void>((done, fail) => {
    waiting = [...waiting, { job: job as Job, done, fail }];
  });
  if (start) idle = work();
  else tell();
  return saved;
}

export const allSaved = () => idle;
export const isSaving = (key: string) => running.some((j) => j.keys.includes(key)) || waiting.some((w) => w.job.keys.includes(key));

// Takes the newest answer back before its save has begun. False when there is none, and it must be undone the usual way.
export function takeBack(): boolean {
  const last = waiting[waiting.length - 1];
  if (!last) return false;
  waiting = waiting.slice(0, -1);
  last.done();
  tell();
  return true;
}

// Reads a list, again if a save ended meanwhile, and leaves out the rows still being saved.
export async function readList<T>(read: () => Promise<T[]>, key: (item: T) => string): Promise<T[]> {
  for (let tries = 0; ; tries += 1) {
    const at = ended;
    const list = await read();
    if (at === ended || tries >= 4) return list.filter((i) => !isSaving(key(i)));
  }
}

// A new reading of a list, with the rows that did not change kept as they are, so that only the others are drawn again.
export function keepRows<T>(before: T[] | null, now: T[], key: (item: T) => string): T[] {
  if (!before) return now;
  const old = new Map(before.map((i) => [key(i), i]));
  const next = now.map((i) => {
    const o = old.get(key(i));
    return o && JSON.stringify(o) === JSON.stringify(i) ? o : i;
  });
  return next.length === before.length && next.every((i, n) => i === before[n]) ? before : next;
}

const count = () => waiting.length + running.length;
export function useSavingCount(): number {
  return useSyncExternalStore((l) => {
    listeners.add(l);
    return () => listeners.delete(l);
  }, count);
}
