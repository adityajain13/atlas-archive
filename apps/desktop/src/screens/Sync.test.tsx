import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../api';
import type { SyncState } from '../api/types';
import { SyncProvider } from '../state/SyncContext';
import { Sync } from './Sync';

// Invented names, codes and addresses only.
const base = (over: Partial<SyncState> = {}): SyncState => ({
  role: 'pc',
  device_name: 'Desk PC',
  peers: [],
  activity: { kind: 'idle', done: 0, total: 0, message: null },
  asks: [],
  pairing: null,
  listening: true,
  start_with_windows: false,
  ...over,
});

const phonePaired = (over: Partial<SyncState> = {}): SyncState =>
  base({
    role: 'phone',
    device_name: 'Test phone',
    peers: [{ id: 'pc-1', name: 'Desk PC', last_sync: new Date(Date.now() - 2 * 60_000).toISOString(), last_result: { fics_in: 3, fics_out: 1, changes_in: 0, changes_out: 0 }, reachable: true }],
    ...over,
  });

function stubBackend(state: SyncState) {
  let current = state;
  vi.spyOn(api, 'syncState').mockImplementation(async () => current);
  vi.spyOn(api, 'onSyncChanged').mockResolvedValue(() => {});
  vi.spyOn(api, 'onLibraryChanged').mockResolvedValue(() => {});
  return {
    set(next: SyncState) {
      current = next;
    },
  };
}

function renderSync() {
  return render(
    <SyncProvider>
      <MemoryRouter initialEntries={['/sync']}>
        <Sync />
      </MemoryRouter>
    </SyncProvider>,
  );
}

beforeEach(() => {
  vi.spyOn(api, 'syncNow').mockResolvedValue();
  vi.spyOn(api, 'syncForget').mockResolvedValue();
  vi.spyOn(api, 'syncAnswerRemoval').mockResolvedValue();
  vi.spyOn(api, 'syncSetStartWithWindows').mockResolvedValue();
  vi.spyOn(api, 'syncSetDeviceName').mockResolvedValue();
  vi.spyOn(api, 'syncStartPairing').mockResolvedValue();
  vi.spyOn(api, 'syncStopPairing').mockResolvedValue();
});

afterEach(() => {
  vi.restoreAllMocks();
  delete (window as { AtlasAndroid?: unknown }).AtlasAndroid;
});

describe('Sync on the PC', () => {
  it('explains what it does and offers the code', async () => {
    stubBackend(base());
    renderSync();
    expect(await screen.findByText(/Nothing goes online\./)).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Sync', level: 1 })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Connect your phone' })).toBeTruthy();
  });

  it('shows the code in two groups, read as digits, with the time left and the phone steps', async () => {
    const backend = stubBackend(base());
    renderSync();
    fireEvent.click(await screen.findByRole('button', { name: 'Connect your phone' }));
    expect(api.syncStartPairing).toHaveBeenCalledTimes(1);
    backend.set(base({ pairing: { code: '482913', expires_in: 300, addresses: ['192.168.1.20'] } }));
    // Re-read the state through the sync-changed event the provider listens for.
    const changed = vi.mocked(api.onSyncChanged).mock.calls[0]?.[0];
    await act(async () => changed?.());
    const code = await screen.findByLabelText('4 8 2 9 1 3');
    expect(code.textContent).toBe('482 913');
    expect(screen.getByText('Code ends in 5:00')).toBeTruthy();
    expect(screen.getByText(/On your phone, open Library and tap Sync with your PC\. Pick this PC and type this code\./)).toBeTruthy();
    expect(screen.getByText(/Type this there instead: 192\.168\.1\.20/)).toBeTruthy();
    expect(screen.getByText(/Allow it for private networks\./)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(api.syncStopPairing).toHaveBeenCalledTimes(1));
  });

  it('sets start with Windows from the switch', async () => {
    stubBackend(base());
    renderSync();
    const toggle = await screen.findByRole('switch', { name: 'Start with Windows and wait in the tray' });
    expect(toggle.getAttribute('aria-checked')).toBe('false');
    fireEvent.click(toggle);
    await waitFor(() => expect(api.syncSetStartWithWindows).toHaveBeenCalledWith(true));
    expect(screen.getByText('Closing the window keeps it waiting by the clock. Quit from there to stop it.')).toBeTruthy();
  });

  it('shows a paired phone with its result in words and asks it to confirm a disconnect', async () => {
    stubBackend(
      base({
        peers: [{ id: 'phone-1', name: 'Test phone', last_sync: null, last_result: { fics_in: 3, fics_out: 1, changes_in: 0, changes_out: 0 }, reachable: true }],
      }),
    );
    renderSync();
    expect(await screen.findByText('Not synced yet')).toBeTruthy();
    expect(screen.getByText('3 fics came in, 1 fic went out.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Sync now' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Disconnect' }));
    const dialog = await screen.findByRole('alertdialog');
    expect(within(dialog).getByText('Fics stay on both. They just stop syncing.')).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Disconnect' }));
    await waitFor(() => expect(api.syncForget).toHaveBeenCalledWith('phone-1'));
  });
});

describe('Sync on the phone', () => {
  beforeEach(() => {
    vi.spyOn(api, 'syncFind').mockResolvedValue([{ name: 'Desk PC', address: '192.168.1.20:47855', id: 'pc-1' }]);
    vi.spyOn(api, 'syncPair').mockResolvedValue({ id: 'pc-1', name: 'Desk PC', last_sync: null, last_result: null, reachable: true });
  });

  it('finds a PC, then takes the code and pairs with it', async () => {
    stubBackend(base({ role: 'phone', device_name: 'Test phone' }));
    renderSync();
    fireEvent.click(await screen.findByRole('button', { name: 'Find my PC' }));
    fireEvent.click(await screen.findByRole('button', { name: /Desk PC/ }));
    const field = await screen.findByLabelText('Code from your PC');
    expect(field.getAttribute('inputmode')).toBe('numeric');
    expect(field.getAttribute('autocomplete')).toBe('one-time-code');
    const connect = screen.getByRole('button', { name: 'Connect' }) as HTMLButtonElement;
    expect(connect.disabled).toBe(true);
    // A paste with a space in it keeps only the digits.
    fireEvent.change(field, { target: { value: '482 91' } });
    expect(connect.disabled).toBe(true);
    fireEvent.change(field, { target: { value: '482 913' } });
    expect((field as HTMLInputElement).value).toBe('482 913');
    expect(connect.disabled).toBe(false);
    fireEvent.click(connect);
    await waitFor(() => expect(api.syncPair).toHaveBeenCalledWith('192.168.1.20:47855', '482913'));
  });

  it('says no PC was found, with a checklist and the way to type an address', async () => {
    vi.mocked(api.syncFind).mockResolvedValue([]);
    stubBackend(base({ role: 'phone', device_name: 'Test phone' }));
    renderSync();
    fireEvent.click(await screen.findByRole('button', { name: 'Find my PC' }));
    expect(await screen.findByText('No PC found.')).toBeTruthy();
    expect(screen.getByText('Did you press Connect your phone on the PC?')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
    expect(screen.getByRole('button', { name: "Type the PC's address" })).toBeTruthy();
  });

  it('shows the address and code steps for a typed address, and asks Android first', async () => {
    const asked = vi.fn();
    (window as { AtlasAndroid?: unknown }).AtlasAndroid = {
      askLocalNetwork() {
        asked();
        queueMicrotask(() => window.dispatchEvent(new CustomEvent('atlas-local-network', { detail: 'granted' })));
      },
    };
    stubBackend(base({ role: 'phone', device_name: 'Test phone' }));
    renderSync();
    fireEvent.click(await screen.findByRole('button', { name: "Type the PC's address" }));
    fireEvent.change(screen.getByLabelText("The PC's address"), { target: { value: '192.168.1.20' } });
    fireEvent.click(screen.getByRole('button', { name: 'Next' }));
    fireEvent.change(await screen.findByLabelText('Code from your PC'), { target: { value: '482913' } });
    fireEvent.click(screen.getByRole('button', { name: 'Connect' }));
    await waitFor(() => expect(api.syncPair).toHaveBeenCalledWith('192.168.1.20', '482913'));
    expect(asked).toHaveBeenCalledTimes(1);
  });

  it('stops the search and says what to allow when Android denies the local network', async () => {
    (window as { AtlasAndroid?: unknown }).AtlasAndroid = {
      askLocalNetwork() {
        queueMicrotask(() => window.dispatchEvent(new CustomEvent('atlas-local-network', { detail: 'denied' })));
      },
    };
    stubBackend(base({ role: 'phone', device_name: 'Test phone' }));
    renderSync();
    fireEvent.click(await screen.findByRole('button', { name: 'Find my PC' }));
    expect(
      await screen.findByText(
        "Android is not letting the app reach your PC. Allow nearby devices for Fanfiction Archive in Android's settings, then try again.",
      ),
    ).toBeTruthy();
    expect(api.syncFind).not.toHaveBeenCalled();
  });

  it('does not block the search when this shell has no local network question', async () => {
    (window as { AtlasAndroid?: unknown }).AtlasAndroid = {};
    stubBackend(base({ role: 'phone', device_name: 'Test phone' }));
    renderSync();
    fireEvent.click(await screen.findByRole('button', { name: 'Find my PC' }));
    await waitFor(() => expect(api.syncFind).toHaveBeenCalledTimes(1));
  });

  it('does not ask Android before a typed address when the answer is denied, and does not pair', async () => {
    (window as { AtlasAndroid?: unknown }).AtlasAndroid = {
      askLocalNetwork() {
        queueMicrotask(() => window.dispatchEvent(new CustomEvent('atlas-local-network', { detail: 'denied' })));
      },
    };
    stubBackend(base({ role: 'phone', device_name: 'Test phone' }));
    renderSync();
    fireEvent.click(await screen.findByRole('button', { name: "Type the PC's address" }));
    fireEvent.change(screen.getByLabelText("The PC's address"), { target: { value: '192.168.1.20' } });
    fireEvent.click(screen.getByRole('button', { name: 'Next' }));
    fireEvent.change(await screen.findByLabelText('Code from your PC'), { target: { value: '482913' } });
    fireEvent.click(screen.getByRole('button', { name: 'Connect' }));
    expect(await screen.findByText(/Android is not letting the app reach your PC/)).toBeTruthy();
    expect(api.syncPair).not.toHaveBeenCalled();
  });

  it('shows a paired PC with Sync now, the progress, and Try again after an error', async () => {
    const backend = stubBackend(phonePaired());
    renderSync();
    // The phone also syncs once at start, so count from here.
    await screen.findByRole('button', { name: 'Sync now' });
    const before = vi.mocked(api.syncNow).mock.calls.length;
    fireEvent.click(screen.getByRole('button', { name: 'Sync now' }));
    await waitFor(() => expect(vi.mocked(api.syncNow).mock.calls.length).toBe(before + 1));
    backend.set(phonePaired({ activity: { kind: 'syncing', done: 12, total: 40, message: null } }));
    const changed = vi.mocked(api.onSyncChanged).mock.calls[0]?.[0];
    await act(async () => changed?.());
    expect(await screen.findByText('Syncing 12 of 40')).toBeTruthy();
    backend.set(phonePaired({ activity: { kind: 'error', done: 0, total: 0, message: 'Your PC was not found. Is it on, on the same Wi-Fi, and is Fanfiction Archive running?' } }));
    await act(async () => changed?.());
    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
  });
});

describe('asks', () => {
  const asks = [
    { fic_id: 2, title: 'Salt on the Stairs', author: 'fernlark', from_name: 'Test phone', removed_at: null },
    { fic_id: 3, title: 'Low Tide Letters', author: 'oldchalk', from_name: 'Test phone', removed_at: null },
  ];

  it('lists the removals under the other device and answers each one', async () => {
    const backend = stubBackend(base({ asks: [asks[0]] }));
    renderSync();
    expect(await screen.findByRole('heading', { name: 'Removed on Test phone' })).toBeTruthy();
    expect(screen.getByText('Salt on the Stairs')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Remove all here too' })).toBeNull();
    backend.set(base());
    fireEvent.click(screen.getByRole('button', { name: 'Keep it here' }));
    await waitFor(() => expect(api.syncAnswerRemoval).toHaveBeenCalledWith(2, false));
  });

  it('removes all of them only after a confirm', async () => {
    stubBackend(base({ asks }));
    renderSync();
    fireEvent.click(await screen.findByRole('button', { name: 'Remove all here too' }));
    const dialog = await screen.findByRole('alertdialog');
    expect(api.syncAnswerRemoval).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Remove all here too' }));
    await waitFor(() => expect(api.syncAnswerRemoval).toHaveBeenCalledTimes(2));
    expect(api.syncAnswerRemoval).toHaveBeenNthCalledWith(1, 2, true);
    expect(api.syncAnswerRemoval).toHaveBeenNthCalledWith(2, 3, true);
  });
});

describe('the Sync screen on a phone that is unpaired', () => {
  it('has the title and the search step', async () => {
    stubBackend(base({ role: 'phone', device_name: 'Test phone' }));
    renderSync();
    expect(await screen.findByRole('heading', { name: 'Sync', level: 1 })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Find my PC' })).toBeTruthy();
  });
});

it('a paired phone can turn the sync at home off, and a PC has no such switch', async () => {
  stubBackend(phonePaired());
  const on = vi.spyOn(api, 'homeSyncOn').mockResolvedValue(true);
  const set = vi.spyOn(api, 'homeSyncSet').mockResolvedValue();
  const { unmount } = render(
    <MemoryRouter>
      <SyncProvider>
        <Sync />
      </SyncProvider>
    </MemoryRouter>,
  );
  const sw = await screen.findByRole('switch', { name: 'Sync by itself when you get home' });
  expect(sw.getAttribute('aria-checked')).toBe('true');
  fireEvent.click(sw);
  await waitFor(() => expect(set).toHaveBeenCalledWith(false));
  unmount();
  on.mockClear();
  stubBackend(base());
  render(
    <MemoryRouter>
      <SyncProvider>
        <Sync />
      </SyncProvider>
    </MemoryRouter>,
  );
  await screen.findByText('Start with Windows and wait in the tray');
  expect(screen.queryByRole('switch', { name: 'Sync by itself when you get home' })).toBeNull();
});

it('a long sync shows its progress in the phone\'s notification, and a short one does not', async () => {
  const syncUpdate = vi.fn();
  const syncEnd = vi.fn();
  window.AtlasAndroid = { syncUpdate, syncEnd } as unknown as NonNullable<Window['AtlasAndroid']>;
  try {
    const backend = stubBackend(phonePaired());
    vi.spyOn(api, 'syncNow').mockResolvedValue();
    vi.spyOn(api, 'homeSyncOn').mockResolvedValue(null);
    let changed = () => {};
    vi.spyOn(api, 'onSyncChanged').mockImplementation(async (cb) => {
      changed = cb;
      return () => {};
    });
    render(
      <MemoryRouter>
        <SyncProvider>
          <Sync />
        </SyncProvider>
      </MemoryRouter>,
    );
    await screen.findByRole('heading', { name: 'Desk PC' });
    const go = async (activity: SyncState['activity']) => {
      backend.set(phonePaired({ activity }));
      await act(async () => changed());
    };
    await go({ kind: 'syncing', done: 1, total: 2, message: null });
    expect(syncUpdate).not.toHaveBeenCalled();
    await go({ kind: 'syncing', done: 119, total: 1226, message: null });
    expect(syncUpdate).toHaveBeenLastCalledWith('Syncing with Desk PC', '119 of 1,226');
    await go({ kind: 'idle', done: 0, total: 0, message: null });
    expect(syncEnd).toHaveBeenCalledTimes(1);
  } finally {
    delete window.AtlasAndroid;
  }
});

it('the sync at home can keep to one Wi-Fi, and says what Android still needs', async () => {
  stubBackend(phonePaired());
  const wifi = { name: null as string | null, allowed: false, location: true };
  vi.spyOn(api, 'homeSyncOn').mockResolvedValue(true);
  vi.spyOn(api, 'homeWifi').mockImplementation(async () => ({ ...wifi }));
  const pick = vi.spyOn(api, 'homeWifiPick').mockResolvedValueOnce('location_off').mockImplementation(async () => {
    wifi.name = 'Lamp Room';
    return 'saved';
  });
  vi.spyOn(api, 'homeWifiAllow').mockImplementation(async () => {
    wifi.allowed = true;
  });
  render(
    <MemoryRouter>
      <SyncProvider>
        <Sync />
      </SyncProvider>
    </MemoryRouter>,
  );
  await screen.findByText('On any Wi-Fi');
  fireEvent.click(screen.getByRole('button', { name: 'Only on the Wi-Fi I am on now' }));
  await screen.findByText(/^Turn on Location on the phone/);
  fireEvent.click(screen.getByRole('button', { name: 'Only on the Wi-Fi I am on now' }));
  await screen.findByText('Only on Lamp Room');
  expect(pick).toHaveBeenCalledTimes(2);
  fireEvent.click(screen.getByRole('button', { name: 'Allow all the time' }));
  await waitFor(() => expect(screen.queryByText(/^One more step/)).toBeNull());
  expect(screen.getByText('Only on Lamp Room')).toBeTruthy();
});

it('a sync that could not be read at first can be asked for again', async () => {
  stubBackend(phonePaired());
  vi.spyOn(api, 'syncState').mockRejectedValueOnce('Sync is not ready yet.');
  render(
    <MemoryRouter>
      <SyncProvider>
        <Sync />
      </SyncProvider>
    </MemoryRouter>,
  );
  await screen.findByText('Sync is not ready yet.');
  expect(screen.getByRole('link', { name: '‹ Settings' })).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
  await waitFor(() => expect(screen.queryByText('Sync is not ready yet.')).toBeNull());
});
