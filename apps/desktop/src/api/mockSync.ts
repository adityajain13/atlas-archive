// The sync side of the in-memory mock (browser and tests). Invented device names, codes and addresses only.
// The page's address picks the role and the state: ?role=phone, and ?sync= one of: unpaired (default), pairing,
// paired, syncing, error, notfound, asks, nopc (phone only: no PC is found).
import type { Backend, HomeWifi } from './backend';
import type { FoundPc, RemovalAsk, SyncPeer, SyncRole, SyncState } from './types';
import { PC_NOT_FOUND } from '../lib/sync';

export const MOCK_CODE = '482913';
const MOCK_PC_ADDRESS = '192.168.1.20';
const MOCK_PC_NAME = 'Desk PC';

type Preset = 'unpaired' | 'pairing' | 'paired' | 'syncing' | 'error' | 'notfound' | 'asks' | 'nopc';
const PRESETS: Preset[] = ['unpaired', 'pairing', 'paired', 'syncing', 'error', 'notfound', 'asks', 'nopc'];

function readRoute(): { role: SyncRole; preset: Preset } {
  const params = typeof window !== 'undefined' ? new URLSearchParams(window.location.search) : new URLSearchParams();
  const role: SyncRole = params.get('role') === 'phone' ? 'phone' : 'pc';
  const wanted = params.get('sync') as Preset | null;
  const preset = wanted && PRESETS.includes(wanted) ? wanted : 'unpaired';
  return { role, preset };
}

const PHONE_PEER: SyncPeer = {
  id: 'pc-1',
  name: MOCK_PC_NAME,
  last_sync: new Date(Date.now() - 2 * 60_000).toISOString(),
  last_result: { fics_in: 3, fics_out: 1, changes_in: 6, changes_out: 2 },
  reachable: true,
};

const PC_PEER: SyncPeer = {
  id: 'phone-1',
  name: 'Test phone',
  last_sync: new Date(Date.now() - 2 * 60_000).toISOString(),
  last_result: { fics_in: 1, fics_out: 3, changes_in: 2, changes_out: 6 },
  reachable: true,
};

export interface MockSyncHooks {
  // Titles and authors for the asks, from the library in the mock.
  ficSummary(id: number): { title: string; author: string } | null;
  // Removes a fic here, as if the person had removed it.
  removeHere(id: number): void;
}

export function createMockSync(hooks: MockSyncHooks): Pick<Backend, 'syncState' | 'syncNow' | 'syncForget' | 'syncAnswerRemoval' | 'syncSetDeviceName' | 'syncStartPairing' | 'syncStopPairing' | 'syncSetStartWithWindows' | 'syncFind' | 'syncPair' | 'homeSyncOn' | 'homeSyncSet' | 'homeWifi' | 'homeWifiPick' | 'homeWifiAllow' | 'homeWifiClear' | 'onSyncChanged'> {
  const { role, preset } = readRoute();
  const listeners = new Set<() => void>();
  const isPc = role === 'pc';
  const wrongTries = { n: 0 };

  const asksFor = (): RemovalAsk[] => {
    if (preset !== 'asks') return [];
    const wanted: [number, string][] = [
      [2, 'Test phone'],
      [3, 'Test phone'],
    ];
    return wanted.flatMap(([id, from]) => {
      const f = hooks.ficSummary(id);
      return f ? [{ fic_id: id, title: f.title, author: f.author, from_name: from, removed_at: new Date(Date.UTC(2026, 11, 25)).toISOString() }] : [];
    });
  };

  const state: SyncState = {
    role,
    device_name: isPc ? MOCK_PC_NAME : 'Test phone',
    peers: [],
    activity: { kind: 'idle', done: 0, total: 0, message: null },
    asks: [],
    pairing: null,
    listening: isPc,
    start_with_windows: false,
  };

  // Presets set the starting state. The phone and the PC each have their own peer shape.
  if (preset === 'paired' || preset === 'asks') state.peers = [isPc ? PC_PEER : PHONE_PEER];
  if (preset === 'pairing' && isPc) state.pairing = { code: MOCK_CODE, expires_in: 300, addresses: [MOCK_PC_ADDRESS] };
  if (preset === 'syncing') {
    state.peers = [PHONE_PEER];
    state.activity = { kind: 'syncing', done: 12, total: 40, message: null };
  }
  if (preset === 'error') {
    state.peers = [PHONE_PEER];
    state.activity = { kind: 'error', done: 0, total: 0, message: 'Sync stopped part way. Check the Wi-Fi and try again.' };
  }
  if (preset === 'notfound') {
    state.peers = [{ ...PHONE_PEER, reachable: false }];
    state.activity = { kind: 'error', done: 0, total: 0, message: PC_NOT_FOUND };
  }
  state.asks = asksFor();

  const emit = () => {
    for (const cb of listeners) cb();
  };
  const snapshot = (): SyncState => ({ ...state, peers: state.peers.map((p) => ({ ...p })), asks: [...state.asks], activity: { ...state.activity }, pairing: state.pairing ? { ...state.pairing } : null });

  const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

  let homeOn = true;
  const wifi: HomeWifi = { name: null, allowed: false, location: true };
  return {
    async homeSyncOn() {
      return isPc ? null : homeOn;
    },
    async homeWifi() {
      return isPc ? null : { ...wifi };
    },
    async homeWifiPick() {
      wifi.name = 'Lamp Room';
      return 'saved';
    },
    async homeWifiAllow() {
      wifi.allowed = true;
    },
    async homeWifiClear() {
      wifi.name = null;
    },
    async homeSyncSet(on) {
      homeOn = on;
    },
    async syncState() {
      return snapshot();
    },

    async syncNow() {
      if (isPc) return;
      if (state.peers.length === 0) throw new Error('Connect to your PC first.');
      // The syncing preset stays in its run, so the progress can be seen.
      if (preset === 'syncing') return;
      if (preset === 'notfound') {
        state.activity = { kind: 'error', done: 0, total: 0, message: PC_NOT_FOUND };
        emit();
        throw new Error(PC_NOT_FOUND);
      }
      if (preset === 'error') {
        state.activity = { kind: 'error', done: 0, total: 0, message: 'Sync stopped part way. Check the Wi-Fi and try again.' };
        emit();
        throw new Error('Sync stopped part way. Check the Wi-Fi and try again.');
      }
      state.activity = { kind: 'syncing', done: 0, total: 40, message: null };
      emit();
      for (let done = 8; done <= 40; done += 8) {
        await wait(250);
        state.activity = { ...state.activity, done };
        emit();
      }
      await wait(150);
      state.activity = { kind: 'idle', done: 0, total: 0, message: null };
      state.peers = state.peers.map((p) => ({ ...p, last_sync: new Date().toISOString(), last_result: { fics_in: 3, fics_out: 1, changes_in: 6, changes_out: 2 }, reachable: true }));
      emit();
    },

    async syncForget(peerId) {
      state.peers = state.peers.filter((p) => p.id !== peerId);
      emit();
    },

    async syncAnswerRemoval(ficId, remove) {
      state.asks = state.asks.filter((a) => a.fic_id !== ficId);
      if (remove) hooks.removeHere(ficId);
      emit();
    },

    async syncSetDeviceName(name) {
      const clean = name.trim();
      if (!clean) throw new Error('Give this device a name.');
      state.device_name = clean;
      emit();
    },

    async syncStartPairing() {
      if (!isPc) throw new Error('Only the PC can show a code.');
      state.pairing = { code: MOCK_CODE, expires_in: 300, addresses: [MOCK_PC_ADDRESS] };
      emit();
    },

    async syncStopPairing() {
      state.pairing = null;
      emit();
    },

    async syncSetStartWithWindows(on) {
      state.start_with_windows = on;
      emit();
    },

    async syncFind(): Promise<FoundPc[]> {
      await wait(300);
      if (preset === 'nopc') return [];
      return [{ name: MOCK_PC_NAME, address: `${MOCK_PC_ADDRESS}:47855`, id: 'pc-1' }];
    },

    async syncPair(address, code) {
      const typed = address.trim();
      if (!/^\d{1,3}(\.\d{1,3}){3}(:\d{1,5})?$/.test(typed)) throw new Error('Type the address as four numbers, like 192.168.1.20.');
      if (preset === 'nopc' || typed.replace(/:\d+$/, '') !== MOCK_PC_ADDRESS) throw new Error(PC_NOT_FOUND);
      if (code.replace(/\D/g, '') !== MOCK_CODE) {
        wrongTries.n += 1;
        throw new Error('The code is not right. Check it on your PC.');
      }
      const peer = { ...PHONE_PEER, last_sync: null, last_result: null };
      state.peers = [peer];
      state.activity = { kind: 'idle', done: 0, total: 0, message: null };
      emit();
      return { ...peer };
    },

    async onSyncChanged(cb) {
      listeners.add(cb);
      return () => {
        listeners.delete(cb);
      };
    },
  };
}
