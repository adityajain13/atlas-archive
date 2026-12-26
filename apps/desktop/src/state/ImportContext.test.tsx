import { act, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ImportOutcome, ImportProgress } from '../api/types';
import { ImportProvider, useImport } from './ImportContext';

// The api is replaced by a fake that lets the test send progress for each job, the way the Rust worker does.
const { importPaths, progressListeners } = vi.hoisted(() => ({
  importPaths: vi.fn(),
  progressListeners: new Set<(p: ImportProgress) => void>(),
}));

vi.mock('../api', () => ({
  api: {
    importPaths,
    cancelImport: vi.fn(),
    onImportProgress: async (cb: (p: ImportProgress) => void) => {
      progressListeners.add(cb);
      return () => progressListeners.delete(cb);
    },
    onFileDrop: async () => () => {},
  },
}));

vi.mock('./LibraryContext', () => ({
  useLibrary: () => ({ reload: async () => {} }),
}));

function send(p: ImportProgress) {
  for (const cb of progressListeners) cb(p);
}

const outcome = (name: string): ImportOutcome => ({ kind: 'failed', name, reason: 'Not an EPUB.' });

let api: ReturnType<typeof useImport> | null = null;
function Probe() {
  api = useImport();
  return (
    <p>
      running {String(api.running)} queued {api.queued} results {api.results ? api.results.map((r) => (r.kind === 'failed' ? r.name : r.kind)).join(',') : 'none'}
    </p>
  );
}

beforeEach(() => {
  importPaths.mockReset();
  let nextJob = 0;
  importPaths.mockImplementation(async () => ++nextJob);
  progressListeners.clear();
  api = null;
});

afterEach(() => {
  progressListeners.clear();
});

async function mount() {
  render(
    <ImportProvider>
      <Probe />
    </ImportProvider>,
  );
  await act(async () => {});
}

describe('import queue in the import context', () => {
  it('holds a batch that arrives during an import and starts it when the import ends', async () => {
    await mount();

    await act(async () => {
      await api!.start(['a.epub']);
    });
    await act(async () => {
      await api!.start(['b.epub']);
    });
    expect(importPaths).toHaveBeenCalledTimes(1);
    expect(importPaths).toHaveBeenLastCalledWith(['a.epub']);
    expect(screen.getByText(/queued 1/)).toBeTruthy();

    await act(async () => {
      send({ job: 1, done: 1, total: 1, current: null, finished: true, results: [outcome('a.epub')] });
      await Promise.resolve();
    });

    expect(importPaths).toHaveBeenCalledTimes(2);
    expect(importPaths).toHaveBeenLastCalledWith(['b.epub']);
    expect(screen.getByText(/queued 0/)).toBeTruthy();
    // The first batch's results wait with the second's; nothing is shown until the chain ends.
    expect(screen.getByText(/results none/)).toBeTruthy();
  });

  it('shows the results of every batch in the chain together, in order', async () => {
    await mount();
    await act(async () => {
      await api!.start(['a.epub']);
    });
    await act(async () => {
      await api!.start(['b.epub']);
    });

    await act(async () => {
      send({ job: 1, done: 1, total: 1, current: null, finished: true, results: [outcome('a.epub')] });
      await Promise.resolve();
    });
    await act(async () => {
      send({ job: 2, done: 1, total: 1, current: null, finished: true, results: [outcome('b.epub')] });
      await Promise.resolve();
    });

    expect(screen.getByText(/running false/)).toBeTruthy();
    expect(screen.getByText(/results a\.epub,b\.epub/)).toBeTruthy();
  });

  it('ignores progress for a job that is not the current one', async () => {
    await mount();
    await act(async () => {
      await api!.start(['a.epub']);
    });
    await act(async () => {
      send({ job: 99, done: 1, total: 1, current: null, finished: true, results: [outcome('stray.epub')] });
      await Promise.resolve();
    });
    expect(screen.getByText(/running true/)).toBeTruthy();
    expect(screen.getByText(/results none/)).toBeTruthy();
  });

  it('starts a batch straight away when nothing is running', async () => {
    await mount();
    await act(async () => {
      await api!.start(['only.epub']);
    });
    expect(importPaths).toHaveBeenCalledWith(['only.epub']);
    expect(screen.getByText(/queued 0/)).toBeTruthy();
  });
});
