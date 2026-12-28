import { act, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../api';
import type { SyncState } from '../api/types';
import { AUTO_AFTER_CHANGE_MS, AUTO_EVERY_MS, SyncProvider, useSync } from './SyncContext';
import { SyncLink } from '../components/SyncLink';

const phone = (over: Partial<SyncState> = {}): SyncState => ({
  role: 'phone',
  device_name: 'Test phone',
  peers: [{ id: 'pc-1', name: 'Desk PC', last_sync: null, last_result: null, reachable: true }],
  activity: { kind: 'idle', done: 0, total: 0, message: null },
  asks: [],
  pairing: null,
  listening: false,
  start_with_windows: false,
  ...over,
});

let libraryCb: (() => void) | null = null;
let syncCb: (() => void) | null = null;

function Probe() {
  const { state } = useSync();
  return <p data-testid="activity">{state ? state.activity.kind : 'none'}</p>;
}

function renderWith(state: SyncState) {
  vi.spyOn(api, 'syncState').mockImplementation(async () => state);
  vi.spyOn(api, 'onSyncChanged').mockImplementation(async (cb) => {
    syncCb = cb;
    return () => {};
  });
  vi.spyOn(api, 'onLibraryChanged').mockImplementation(async (cb) => {
    libraryCb = cb;
    return () => {};
  });
  return render(
    <SyncProvider>
      <MemoryRouter>
        <Probe />
        <SyncLink />
      </MemoryRouter>
    </SyncProvider>,
  );
}

// Lets the provider's pending promises settle under fake timers.
async function flush() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

async function advance(ms: number) {
  await act(async () => {
    vi.advanceTimersByTime(ms);
  });
  await flush();
}

function setVisibility(value: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => value });
  document.dispatchEvent(new Event('visibilitychange'));
}

beforeEach(() => {
  vi.useFakeTimers();
  libraryCb = null;
  syncCb = null;
  vi.spyOn(api, 'syncNow').mockResolvedValue();
  setVisibility('visible');
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  delete (document as unknown as { visibilityState?: unknown }).visibilityState;
});

describe('phone pacing', () => {
  it('syncs at start when paired', async () => {
    renderWith(phone());
    await flush();
    expect(api.syncNow).toHaveBeenCalledTimes(1);
  });

  it('does not sync at all when not paired, or on the PC', async () => {
    renderWith(phone({ peers: [] }));
    await flush();
    await advance(AUTO_EVERY_MS * 3);
    expect(api.syncNow).not.toHaveBeenCalled();
  });

  it('never syncs from the PC side', async () => {
    renderWith(phone({ role: 'pc' }));
    await flush();
    await advance(AUTO_EVERY_MS * 3);
    expect(api.syncNow).not.toHaveBeenCalled();
  });

  it('syncs every 60 s while in view, and not while hidden', async () => {
    renderWith(phone());
    await flush();
    expect(api.syncNow).toHaveBeenCalledTimes(1);
    await advance(AUTO_EVERY_MS);
    expect(api.syncNow).toHaveBeenCalledTimes(2);
    setVisibility('hidden');
    await advance(AUTO_EVERY_MS);
    expect(api.syncNow).toHaveBeenCalledTimes(2);
  });

  it('on coming back to view syncs only when the last run was 30 s or more ago', async () => {
    renderWith(phone());
    await flush();
    setVisibility('hidden');
    await advance(10_000);
    setVisibility('visible');
    await flush();
    expect(api.syncNow).toHaveBeenCalledTimes(1);
    await advance(20_000);
    setVisibility('hidden');
    setVisibility('visible');
    await flush();
    expect(api.syncNow).toHaveBeenCalledTimes(2);
  });

  it('syncs 5 s after a library change made here, once', async () => {
    renderWith(phone());
    await flush();
    // Wait out the quiet time after the start sync, so this change counts as one made here.
    await advance(AUTO_AFTER_CHANGE_MS);
    const before = vi.mocked(api.syncNow).mock.calls.length;
    await act(async () => libraryCb?.());
    await advance(AUTO_AFTER_CHANGE_MS - 1000);
    expect(vi.mocked(api.syncNow).mock.calls.length).toBe(before);
    await advance(1000);
    expect(vi.mocked(api.syncNow).mock.calls.length).toBe(before + 1);
  });

  it('does not treat a library change from a sync as a change made here', async () => {
    renderWith(phone({ activity: { kind: 'syncing', done: 4, total: 40, message: null } }));
    await flush();
    const before = vi.mocked(api.syncNow).mock.calls.length;
    await act(async () => libraryCb?.());
    await advance(AUTO_AFTER_CHANGE_MS * 2);
    expect(vi.mocked(api.syncNow).mock.calls.length).toBe(before);
  });

  it('keeps automatic errors quiet: no throw, and the state shows them on the link', async () => {
    vi.mocked(api.syncNow).mockRejectedValue(new Error('Your PC was not found. Is it on, on the same Wi-Fi, and is Fanfiction Archive running?'));
    vi.spyOn(api, 'syncState').mockResolvedValue(phone());
    renderWith(phone());
    await flush();
    expect(api.syncNow).toHaveBeenCalled();
    // The Library link does not call "not found" an error.
    expect(screen.getByRole('link').textContent).toMatch(/^Not synced with your PC yet$/);
  });
});

describe('the Library link', () => {
  // Waits for the screen with real timers; the pacing above needs fake ones.
  beforeEach(() => {
    vi.useRealTimers();
  });

  it('asks about removals in words, with the count', async () => {
    renderWith(
      phone({
        asks: [
          { fic_id: 1, title: 'A', author: 'x', from_name: 'Desk PC', removed_at: null },
          { fic_id: 2, title: 'B', author: 'y', from_name: 'Desk PC', removed_at: null },
        ],
      }),
    );
    expect((await screen.findByRole('link')).textContent).toBe('2 removed on your PC. Keep them here?');
  });

  it('says "Syncing" while a run is going', async () => {
    renderWith(phone({ activity: { kind: 'syncing', done: 1, total: 4, message: null } }));
    expect((await screen.findByRole('link')).textContent).toBe('Syncing');
  });

  it('shows a real error as needing a look', async () => {
    renderWith(phone({ activity: { kind: 'error', done: 0, total: 0, message: 'Sync stopped part way. Check the Wi-Fi and try again.' } }));
    expect((await screen.findByRole('link')).textContent).toBe('Sync needs a look');
  });

  it('says when it last synced', async () => {
    renderWith(
      phone({
        peers: [{ id: 'pc-1', name: 'Desk PC', last_sync: new Date(Date.now() - 2 * 60_000).toISOString(), last_result: null, reachable: true }],
      }),
    );
    expect((await screen.findByRole('link')).textContent).toBe('Synced with your PC 2 minutes ago');
  });

  it('invites a PC to connect a phone when nothing is paired', async () => {
    renderWith(phone({ role: 'pc', peers: [] }));
    expect((await screen.findByRole('link')).textContent).toBe('Sync with your phone');
  });
});
