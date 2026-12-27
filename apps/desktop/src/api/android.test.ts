import { invoke } from '@tauri-apps/api/core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DropEvent } from './backend';
import { createAndroidBackend } from './android';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  convertFileSrc: (path: string) => path,
}));

const invokeMock = vi.mocked(invoke);

// A fake of the shell's bridge. Each call is recorded so a test can check what the page asked for.
function fakeBridge(overrides: Partial<AtlasAndroidBridge> = {}) {
  const calls: { name: string; args: unknown[] }[] = [];
  const record =
    <T>(name: string, value: T) =>
    (...args: unknown[]) => {
      calls.push({ name, args });
      return value;
    };
  const bridge: AtlasAndroidBridge = {
    pickFiles: record('pickFiles', undefined),
    pickFolder: record('pickFolder', undefined),
    openBook: record('openBook', true),
    shareBook: record('shareBook', undefined),
    saveBook: record('saveBook', undefined),
    siteOpen: record('siteOpen', undefined),
    siteRead: record('siteRead', undefined),
    siteShow: record('siteShow', undefined),
    siteClose: record('siteClose', undefined),
    workUpdate: () => {},
    workEnd: () => {},
    takeLinks: record('takeLinks', ''),
    ...overrides,
  };
  return { bridge, calls };
}

// Lets queued promises settle.
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

// Every subscription a test makes is removed afterwards, so one test's listeners cannot hear another's events.
const subscriptions: (() => void)[] = [];
async function subscribe(cb: (e: DropEvent) => void): Promise<() => void> {
  const unsubscribe = await createAndroidBackend().onFileDrop(cb);
  subscriptions.push(unsubscribe);
  return unsubscribe;
}

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockResolvedValue([]);
});

afterEach(() => {
  while (subscriptions.length) subscriptions.pop()?.();
  delete window.AtlasAndroid;
  Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'visible' });
});

describe('android backend: picking', () => {
  it('opens the system picker through the bridge and resolves null, the files come later', async () => {
    const { bridge, calls } = fakeBridge();
    window.AtlasAndroid = bridge;
    const api = createAndroidBackend();

    expect(await api.pickFiles()).toBeNull();
    expect(await api.pickFolder()).toBeNull();

    expect(calls.map((c) => c.name)).toEqual(['pickFiles', 'pickFolder']);
  });
});

describe('android backend: incoming files', () => {
  it('takes what is waiting once at start and passes it on as a drop', async () => {
    window.AtlasAndroid = fakeBridge().bridge;
    invokeMock.mockResolvedValueOnce(['/cache/incoming/job-1/a.epub']);
    const cb = vi.fn<(e: DropEvent) => void>();

    await subscribe(cb);
    await settle();

    expect(invokeMock).toHaveBeenCalledWith('take_incoming');
    expect(cb).toHaveBeenCalledWith({ kind: 'drop', paths: ['/cache/incoming/job-1/a.epub'] });
  });

  it('does not call back when nothing is waiting', async () => {
    window.AtlasAndroid = fakeBridge().bridge;
    const cb = vi.fn();
    await subscribe(cb);
    await settle();
    expect(cb).not.toHaveBeenCalled();
  });

  it('takes again when the shell says files are ready', async () => {
    window.AtlasAndroid = fakeBridge().bridge;
    const cb = vi.fn();
    await subscribe(cb);
    await settle();

    invokeMock.mockResolvedValueOnce(['/cache/incoming/job-2/b.epub']);
    window.dispatchEvent(new Event('atlas-incoming'));
    await settle();

    expect(cb).toHaveBeenCalledWith({ kind: 'drop', paths: ['/cache/incoming/job-2/b.epub'] });
  });

  it('takes again when the page comes back into view, and not when it goes away', async () => {
    window.AtlasAndroid = fakeBridge().bridge;
    const cb = vi.fn();
    await subscribe(cb);
    await settle();
    const before = invokeMock.mock.calls.length;

    Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'hidden' });
    document.dispatchEvent(new Event('visibilitychange'));
    await settle();
    expect(invokeMock.mock.calls.length).toBe(before);

    Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'visible' });
    document.dispatchEvent(new Event('visibilitychange'));
    await settle();
    expect(invokeMock.mock.calls.length).toBe(before + 1);
  });

  it('stops listening once the subscription is removed', async () => {
    window.AtlasAndroid = fakeBridge().bridge;
    const cb = vi.fn();
    const unsubscribe = await subscribe(cb);
    await settle();
    const before = invokeMock.mock.calls.length;

    unsubscribe();
    window.dispatchEvent(new Event('atlas-incoming'));
    await settle();

    expect(invokeMock.mock.calls.length).toBe(before);
  });

  it('hands batches to the callback in the order they were taken', async () => {
    window.AtlasAndroid = fakeBridge().bridge;
    const seen: string[][] = [];
    let release: (paths: string[]) => void = () => {};
    invokeMock.mockReset();
    invokeMock
      .mockImplementationOnce(() => new Promise<string[]>((resolve) => (release = resolve)))
      .mockResolvedValueOnce(['/cache/incoming/job-2/second.epub']);

    await subscribe((e) => {
      if (e.kind === 'drop') seen.push(e.paths);
    });
    window.dispatchEvent(new Event('atlas-incoming'));
    await settle();
    expect(seen).toEqual([]);

    release(['/cache/incoming/job-1/first.epub']);
    await settle();
    await settle();

    expect(seen).toEqual([['/cache/incoming/job-1/first.epub'], ['/cache/incoming/job-2/second.epub']]);
  });
});

describe('android backend: opening, sharing and saving', () => {
  it('copies the book for the other app and opens it through the bridge', async () => {
    const { bridge, calls } = fakeBridge();
    window.AtlasAndroid = bridge;
    invokeMock.mockResolvedValueOnce('/cache/open/Book.epub');

    await createAndroidBackend().openFic(7);

    expect(invokeMock).toHaveBeenCalledWith('make_copy', { id: 7 });
    expect(calls).toEqual([{ name: 'openBook', args: ['/cache/open/Book.epub'] }]);
  });

  it('says plainly when no app on the phone can open the book', async () => {
    window.AtlasAndroid = fakeBridge({ openBook: () => false }).bridge;
    invokeMock.mockResolvedValueOnce('/cache/open/Book.epub');

    await expect(createAndroidBackend().openFic(7)).rejects.toThrow(
      'No app on this phone can open EPUB files yet. Install a reading app, or use Share.',
    );
  });

  it('shares a copy through the share sheet', async () => {
    const { bridge, calls } = fakeBridge();
    window.AtlasAndroid = bridge;
    invokeMock.mockResolvedValueOnce('/cache/open/Book.epub');

    await createAndroidBackend().shareFic(3);

    expect(calls).toEqual([{ name: 'shareBook', args: ['/cache/open/Book.epub'] }]);
  });

  it('saves a copy: resolves true when the shell reports saved', async () => {
    const { bridge, calls } = fakeBridge();
    window.AtlasAndroid = bridge;
    invokeMock.mockResolvedValueOnce('/cache/open/Book.epub');
    bridge.saveBook = (path: string, name: string) => {
      calls.push({ name: 'saveBook', args: [path, name] });
      window.dispatchEvent(new CustomEvent('atlas-saved', { detail: 'saved' }));
    };

    await expect(createAndroidBackend().saveCopy(5, 'Title - Author.epub')).resolves.toBe(true);
    expect(calls).toEqual([{ name: 'saveBook', args: ['/cache/open/Book.epub', 'Title - Author.epub'] }]);
  });

  it('saves a copy: resolves false when the person cancels', async () => {
    const { bridge } = fakeBridge();
    window.AtlasAndroid = bridge;
    invokeMock.mockResolvedValueOnce('/cache/open/Book.epub');
    bridge.saveBook = () => window.dispatchEvent(new CustomEvent('atlas-saved', { detail: 'cancelled' }));

    await expect(createAndroidBackend().saveCopy(5, 'x.epub')).resolves.toBe(false);
  });

  it('saves a copy: throws a plain error when the save fails', async () => {
    const { bridge } = fakeBridge();
    window.AtlasAndroid = bridge;
    invokeMock.mockResolvedValueOnce('/cache/open/Book.epub');
    bridge.saveBook = () => window.dispatchEvent(new CustomEvent('atlas-saved', { detail: 'failed' }));

    await expect(createAndroidBackend().saveCopy(5, 'x.epub')).rejects.toThrow('The copy could not be saved. Try again.');
  });

  it('saves a copy: a bridge that throws rejects and leaves no listener behind', async () => {
    const { bridge } = fakeBridge({
      saveBook: () => {
        throw new Error('bridge gone');
      },
    });
    window.AtlasAndroid = bridge;
    invokeMock.mockResolvedValueOnce('/cache/open/Book.epub');
    const removeSpy = vi.spyOn(window, 'removeEventListener');

    await expect(createAndroidBackend().saveCopy(5, 'x.epub')).rejects.toThrow('bridge gone');
    expect(removeSpy).toHaveBeenCalledWith('atlas-saved', expect.any(Function));
    removeSpy.mockRestore();
  });
});
