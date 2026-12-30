import { useCallback, useEffect, useState, type FormEvent } from 'react';
import type { HomeWifi, HomeWifiPick } from '../api/backend';
import { api } from '../api';
import type { FoundPc, RemovalAsk, SyncPeer, SyncState } from '../api/types';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { KoboCard } from '../components/KoboCard';
import { Loading } from '../components/Loading';
import { SettingsBack } from '../components/SettingsBack';
import { Switch } from '../components/Switch';
import { Notice } from '../components/Notice';
import { btnDangerText, btnLinkText, btnPrimary, btnSecondary, fieldCls } from '../components/ui';
import { errorText } from '../lib/errors';
import { plural } from '../lib/format';
import { askLocalNetwork, LOCAL_NETWORK_DENIED } from '../lib/localNetwork';
import { isAndroid } from '../lib/platform';
import { codeDigits, codeGroups, lastSyncedText, PC_NOT_FOUND, resultWords } from '../lib/sync';
import { useNow } from '../lib/useNow';
import { useSync } from '../state/SyncContext';

const CARD = 'rounded-2xl border border-line bg-surface p-5';
const H2 = 'text-lg font-semibold tracking-tight lg:text-xl';
const LABEL = 'text-sm text-muted lg:text-base';

// The screen: asks first, then the role's own part. The PC shows a code; the phone finds a PC and types it.
export function Sync() {
  const { state, loadError, refresh } = useSync();
  const [error, setError] = useState<string | null>(null);

  if (!state) {
    if (!loadError) return <Loading label="Loading sync" />;
    return (
      <div className="flex flex-col items-start gap-6">
        <header>
          <SettingsBack />
          <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Sync</h1>
        </header>
        <Notice className="self-stretch">{loadError}</Notice>
        <button type="button" onClick={() => void refresh()} className={btnSecondary}>
          Try again
        </button>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-6">
      <header>
        <SettingsBack />
        <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Sync</h1>
      </header>
      {error && <Notice>{error}</Notice>}
      {state.asks.length > 0 && <Asks asks={state.asks} onDone={refresh} onError={setError} />}
      {state.role === 'pc' ? <PcSync state={state} onError={setError} /> : <PhoneSync state={state} onError={setError} />}
      {state.role === 'pc' && !isAndroid() && <KoboCard />}
    </div>
  );
}

// Removed on the other device. Each fic is kept here or removed here too, and only when the person answers.
function Asks({ asks, onDone, onError }: { asks: RemovalAsk[]; onDone: () => Promise<void>; onError: (m: string | null) => void }) {
  const [busy, setBusy] = useState<Set<number>>(new Set());
  const [confirm, setConfirm] = useState<{ fromName: string; list: RemovalAsk[] } | null>(null);

  const groups = new Map<string, RemovalAsk[]>();
  for (const a of asks) groups.set(a.from_name, [...(groups.get(a.from_name) ?? []), a]);

  const answer = async (ficId: number, remove: boolean) => {
    setBusy((b) => new Set(b).add(ficId));
    onError(null);
    try {
      await api.syncAnswerRemoval(ficId, remove);
      await onDone();
    } catch (e) {
      onError(errorText(e, 'That could not be saved. Try again.'));
    } finally {
      setBusy((b) => {
        const next = new Set(b);
        next.delete(ficId);
        return next;
      });
    }
  };

  const removeAll = async (list: RemovalAsk[]) => {
    setConfirm(null);
    for (const a of list) await answer(a.fic_id, true);
  };

  return (
    <>
      {[...groups.entries()].map(([fromName, list]) => {
        const headingId = `asks-${fromName.replace(/\W+/g, '-')}`;
        return (
          <section key={fromName} aria-labelledby={headingId} className={CARD}>
            <h2 id={headingId} title={fromName} className={`${H2} truncate`}>
              Removed on {fromName}
            </h2>
            <ul className="mt-4 flex flex-col gap-4">
              {list.map((a) => (
                <li key={a.fic_id} className="flex flex-col gap-3 border-t border-line pt-4 first:border-t-0 first:pt-0 sm:flex-row sm:items-center sm:justify-between">
                  <div className="min-w-0">
                    <p className="font-medium text-text">{a.title}</p>
                    <p className="text-sm text-muted">{a.author}</p>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <button type="button" disabled={busy.has(a.fic_id)} onClick={() => void answer(a.fic_id, true)} className={btnDangerText}>
                      Remove here too
                    </button>
                    <button type="button" disabled={busy.has(a.fic_id)} onClick={() => void answer(a.fic_id, false)} className={btnSecondary}>
                      Keep it here
                    </button>
                  </div>
                </li>
              ))}
            </ul>
            {list.length > 1 && (
              <div className="mt-4">
                <button type="button" onClick={() => setConfirm({ fromName, list })} className={btnDangerText}>
                  Remove all here too
                </button>
              </div>
            )}
          </section>
        );
      })}
      <ConfirmDialog
        open={confirm !== null}
        title="Remove all here too?"
        message={confirm ? `${plural(confirm.list.length, 'fic', 'fics')} removed on ${confirm.fromName} will be removed here too.` : ''}
        confirmLabel="Remove all here too"
        danger
        onConfirm={() => confirm && void removeAll(confirm.list)}
        onCancel={() => setConfirm(null)}
      />
    </>
  );
}

// The name of this device, editable. Used on the other device's list of PCs and phones.
function NameCard({ name, onError }: { name: string; onError: (m: string | null) => void }) {
  const { refresh } = useSync();
  const [value, setValue] = useState(name);
  const [saving, setSaving] = useState(false);
  useEffect(() => setValue(name), [name]);

  const save = async (e: FormEvent) => {
    e.preventDefault();
    setSaving(true);
    onError(null);
    try {
      await api.syncSetDeviceName(value.trim());
      await refresh();
    } catch (err) {
      onError(errorText(err, 'The name could not be saved. Try again.'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <section aria-labelledby="device-name" className={CARD}>
      <h2 id="device-name" className={H2}>
        Name
      </h2>
      <form onSubmit={save} className="mt-4 flex flex-col gap-3 sm:flex-row sm:items-end">
        <label className="flex min-w-0 flex-1 flex-col gap-2">
          <span className={LABEL}>This device</span>
          <input className={fieldCls} value={value} maxLength={60} onChange={(e) => setValue(e.target.value)} />
        </label>
        <button type="submit" disabled={saving || value.trim() === '' || value.trim() === name} className={btnSecondary}>
          Save name
        </button>
      </form>
    </section>
  );
}

// One paired device: what it last did, and what to do with it.
function PeerCard({ peer, state, onError, canSyncNow }: { peer: SyncPeer; state: SyncState; onError: (m: string | null) => void; canSyncNow: boolean }) {
  const { refresh, syncNow } = useSync();
  const now = useNow(30_000);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [runError, setRunError] = useState<string | null>(null);
  const syncing = state.activity.kind === 'syncing';
  const activityError = state.activity.kind === 'error' ? state.activity.message : null;
  const headingId = `peer-${peer.id}`;
  const result = resultWords(peer.last_result);
  const shownError = runError ?? activityError;

  const runNow = async () => {
    setBusy(true);
    setRunError(null);
    try {
      await syncNow();
    } catch (e) {
      setRunError(errorText(e, 'Sync stopped. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  const disconnect = async () => {
    setConfirming(false);
    onError(null);
    try {
      await api.syncForget(peer.id);
      await refresh();
    } catch (e) {
      onError(errorText(e, 'The connection could not be removed. Try again.'));
    }
  };

  return (
    <section aria-labelledby={headingId} className={CARD}>
      <h2 id={headingId} title={peer.name} className={`${H2} truncate`}>
        {peer.name}
      </h2>
      <p className="mt-2 text-sm text-muted lg:text-base">{peer.last_sync ? lastSyncedText(peer, now) : 'Not synced yet'}</p>
      {result && <p className="mt-1 text-sm text-text lg:text-base">{result}</p>}
      {syncing && (
        <p role="status" className="mt-3 text-sm text-mossLight lg:text-base">
          Syncing {state.activity.done.toLocaleString('en-US')} of {state.activity.total.toLocaleString('en-US')}
        </p>
      )}
      {shownError && !syncing && (
        <div className="mt-3">
          <Notice>{shownError}</Notice>
        </div>
      )}
      <div className="mt-5 flex flex-wrap gap-2">
        {canSyncNow && (
          <button type="button" disabled={busy || syncing} onClick={() => void runNow()} className={btnPrimary}>
            {shownError ? 'Try again' : 'Sync now'}
          </button>
        )}
        <button type="button" onClick={() => setConfirming(true)} className={btnSecondary}>
          Disconnect
        </button>
      </div>
      <ConfirmDialog
        open={confirming}
        title={`Disconnect ${peer.name}?`}
        message="Fics stay on both. They just stop syncing."
        confirmLabel="Disconnect"
        danger
        onConfirm={() => void disconnect()}
        onCancel={() => setConfirming(false)}
      />
    </section>
  );
}

// The PC: a code for the phone, the list of phones, and the settings for waiting in the tray.
function PcSync({ state, onError }: { state: SyncState; onError: (m: string | null) => void }) {
  const { refresh } = useSync();
  const [busy, setBusy] = useState(false);
  const paired = state.peers.length > 0;

  const start = async () => {
    setBusy(true);
    onError(null);
    try {
      await api.syncStartPairing();
      await refresh();
    } catch (e) {
      onError(errorText(e, 'The code could not be made. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  const toggleWindows = async () => {
    onError(null);
    try {
      await api.syncSetStartWithWindows(!state.start_with_windows);
      await refresh();
    } catch (e) {
      onError(errorText(e, 'That setting could not be changed. Try again.'));
    }
  };

  return (
    <>
      {state.peers.map((peer) => (
        <PeerCard key={peer.id} peer={peer} state={state} onError={onError} canSyncNow={false} />
      ))}
      {state.pairing ? (
        <PairingCard key={state.pairing.code} code={state.pairing.code} expiresIn={state.pairing.expires_in} addresses={state.pairing.addresses} deviceName={state.device_name} onError={onError} onStart={start} busy={busy} />
      ) : (
        <section aria-labelledby="pc-intro" className={CARD}>
          <h2 id="pc-intro" className={H2}>
            {paired ? 'Connect another phone' : 'Connect your phone'}
          </h2>
          <p className="mt-2 text-base text-muted">Your phone and this PC keep the same fics, over your own Wi-Fi. Nothing goes online.</p>
          <div className="mt-5">
            <button type="button" disabled={busy} onClick={() => void start()} className={btnPrimary}>
              Connect your phone
            </button>
          </div>
        </section>
      )}

      <NameCard name={state.device_name} onError={onError} />

      <section aria-labelledby="pc-windows" className={CARD}>
        <h2 id="pc-windows" className={H2}>
          Start
        </h2>
        <div className="mt-4 flex items-center justify-between gap-4">
          <span id="pc-windows-label" className="text-base text-text">
            Start with Windows and wait in the tray
          </span>
          <Switch on={state.start_with_windows} labelledBy="pc-windows-label" onChange={() => void toggleWindows()} />
        </div>
        <p className="mt-3 text-sm text-muted lg:text-base">Closing the window keeps it waiting by the clock. Quit from there to stop it.</p>
      </section>
    </>
  );
}

// The code, large and selectable, with the time left and the address to type on the phone.
function PairingCard({
  code,
  expiresIn,
  addresses,
  deviceName,
  onError,
  onStart,
  busy,
}: {
  code: string;
  expiresIn: number;
  addresses: string[];
  deviceName: string;
  onError: (m: string | null) => void;
  onStart: () => Promise<void>;
  busy: boolean;
}) {
  const { refresh } = useSync();
  const [startedAt] = useState(() => Date.now());
  const now = useNow(1000);
  const left = Math.max(0, expiresIn - Math.floor((now - startedAt) / 1000));
  const ended = left === 0;

  const stop = async () => {
    onError(null);
    try {
      await api.syncStopPairing();
      await refresh();
    } catch (e) {
      onError(errorText(e, 'Could not stop. Try again.'));
    }
  };

  return (
    <section aria-labelledby="pc-code" className={CARD}>
      <h2 id="pc-code" className={H2}>
        Code for your phone
      </h2>
      {ended ? (
        <p className="mt-3 text-base text-text">This code has ended. Start again for a new one.</p>
      ) : (
        <>
          <p aria-label={codeDigits(code)} className="mt-4 select-all font-bold tabular-nums tracking-wider text-5xl lg:text-6xl">
            {codeGroups(code)}
          </p>
          <p className="mt-2 text-sm text-muted lg:text-base">Code ends in {Math.floor(left / 60)}:{String(left % 60).padStart(2, '0')}</p>
          <p className="mt-4 text-base text-text">On your phone, open Library and tap Sync with your PC. Pick this PC and type this code.</p>
          <p className="mt-3 text-sm text-muted lg:text-base">This PC is called {deviceName}.</p>
          {addresses.length > 0 && (
            <p className="mt-3 text-sm text-muted lg:text-base">
              Phone can&apos;t find this PC? Type this there instead: {addresses.join(' or ')}
            </p>
          )}
          <p className="mt-4 text-sm text-muted lg:text-base">Windows may ask to let the app use your network. Allow it for private networks.</p>
        </>
      )}
      <div className="mt-5 flex flex-wrap gap-2">
        {ended ? (
          <button type="button" disabled={busy} onClick={() => void onStart()} className={btnPrimary}>
            Connect your phone
          </button>
        ) : (
          <button type="button" onClick={() => void stop()} className={btnSecondary}>
            Cancel
          </button>
        )}
      </div>
    </section>
  );
}

type PhoneStep =
  | { kind: 'start' }
  | { kind: 'searching' }
  | { kind: 'found'; list: FoundPc[] }
  | { kind: 'none' }
  | { kind: 'address' }
  | { kind: 'code'; address: string; name: string | null; typed: boolean };

const WIFI_PROBLEM: Record<Exclude<HomeWifiPick, 'saved'>, string> = {
  denied: 'Android gives the name of a Wi-Fi only with the precise location. Allow it for Fanfiction Archive in the phone settings, then try again.',
  location_off: 'Turn on Location on the phone, then try again. Android hides the name of the Wi-Fi without it.',
  no_wifi: 'The name of the Wi-Fi could not be read. Connect to your home Wi-Fi and try again.',
};

// Which Wi-Fi the sync at home keeps to: any, or the one the person picked while on it.
function HomeWifiPart() {
  const [wifi, setWifi] = useState<HomeWifi | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(
    () =>
      api
        .homeWifi()
        .then(setWifi)
        .catch(() => {}),
    [],
  );
  // The person can come back from the phone's settings with another answer.
  useEffect(() => {
    void load();
    const onVisible = () => {
      if (document.visibilityState === 'visible') void load();
    };
    document.addEventListener('visibilitychange', onVisible);
    return () => document.removeEventListener('visibilitychange', onVisible);
  }, [load]);

  const run = async (work: () => Promise<HomeWifiPick | void>) => {
    setBusy(true);
    setProblem(null);
    try {
      const r = await work();
      if (r && r !== 'saved') setProblem(WIFI_PROBLEM[r]);
    } catch (e) {
      setProblem(errorText(e, 'That could not be saved. Try again.'));
    } finally {
      setBusy(false);
      await load();
    }
  };

  if (!wifi) return null;
  const waits = wifi.name !== null && (!wifi.allowed || !wifi.location);
  return (
    <div className="mt-5 flex flex-col items-start gap-3 border-t border-line pt-5">
      <p className="max-w-full break-words text-base text-text">{wifi.name === null ? 'On any Wi-Fi' : `Only on ${wifi.name}`}</p>
      {waits && !wifi.allowed && (
        <p className="text-sm text-muted lg:text-base">
          One more step. Android shows a closed app the name of the Wi-Fi only when its location is set to &quot;Allow all the time&quot;. The app reads the name and nothing else.
        </p>
      )}
      {waits && wifi.allowed && <Notice>It cannot sync by itself now: Location is off on the phone, and Android hides the name of the Wi-Fi without it.</Notice>}
      <div className="flex flex-wrap gap-2">
        {wifi.name !== null && !wifi.allowed && (
          <button type="button" disabled={busy} onClick={() => void run(api.homeWifiAllow)} className={btnSecondary}>
            Allow all the time
          </button>
        )}
        <button type="button" disabled={busy} onClick={() => void run(api.homeWifiPick)} className={btnSecondary}>
          {wifi.name === null ? 'Only on the Wi-Fi I am on now' : 'Change to the Wi-Fi I am on now'}
        </button>
        {wifi.name !== null && (
          <button type="button" disabled={busy} onClick={() => void run(api.homeWifiClear)} className={btnLinkText}>
            Any Wi-Fi
          </button>
        )}
      </div>
      {problem && <Notice>{problem}</Notice>}
    </div>
  );
}

// Whether the phone syncs without the app. It is on from the start; the shell runs it.
function HomeCard({ onError }: { onError: (m: string | null) => void }) {
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => {
    let live = true;
    api
      .homeSyncOn()
      .then((v) => live && setOn(v))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  if (on === null) return null;
  const toggle = async () => {
    setOn(!on);
    onError(null);
    try {
      await api.homeSyncSet(!on);
    } catch (e) {
      setOn(on);
      onError(errorText(e, 'That could not be saved. Try again.'));
    }
  };
  return (
    <section aria-labelledby="home-sync" className={CARD}>
      <h2 id="home-sync" className={H2}>
        At home
      </h2>
      <div className="mt-4 flex items-center justify-between gap-4">
        <span id="home-sync-label" className="text-base text-text">
          Sync by itself when you get home
        </span>
        <Switch on={on} labelledBy="home-sync-label" onChange={() => void toggle()} />
      </div>
      <p className="mt-3 text-sm text-muted lg:text-base">When this phone joins your home Wi-Fi it syncs with your PC and stops, with the app closed.</p>
      {on && <HomeWifiPart />}
    </section>
  );
}

// The phone before it is paired: find a PC, or type its address, then the code from the PC.
function PhoneSync({ state, onError }: { state: SyncState; onError: (m: string | null) => void }) {
  const { refresh } = useSync();
  const [step, setStep] = useState<PhoneStep>({ kind: 'start' });
  const [denied, setDenied] = useState(false);
  const [typedAddress, setTypedAddress] = useState('');
  const [code, setCode] = useState('');
  const [connecting, setConnecting] = useState(false);
  const [pairError, setPairError] = useState<string | null>(null);
  const paired = state.peers.length > 0;

  // Android asks first. A denied answer stops the search and says what to allow.
  const find = async () => {
    setDenied(false);
    onError(null);
    setStep({ kind: 'searching' });
    if (!(await askLocalNetwork())) {
      setDenied(true);
      setStep({ kind: 'start' });
      return;
    }
    try {
      const list = await api.syncFind();
      setStep(list.length > 0 ? { kind: 'found', list } : { kind: 'none' });
    } catch (e) {
      onError(errorText(e, 'Looking for your PC did not work. Try again.'));
      setStep({ kind: 'start' });
    }
  };

  const connect = async (e: FormEvent) => {
    e.preventDefault();
    if (step.kind !== 'code') return;
    setPairError(null);
    setConnecting(true);
    try {
      if (step.typed && !(await askLocalNetwork())) {
        setDenied(true);
        return;
      }
      await api.syncPair(step.address, code);
      await refresh();
    } catch (err) {
      setPairError(errorText(err, PC_NOT_FOUND));
    } finally {
      setConnecting(false);
    }
  };

  if (paired) {
    return (
      <>
        {state.peers.map((peer) => (
          <PeerCard key={peer.id} peer={peer} state={state} onError={onError} canSyncNow />
        ))}
        {paired && <HomeCard onError={onError} />}
      <NameCard name={state.device_name} onError={onError} />
      </>
    );
  }

  return (
    <section aria-labelledby="phone-pair" className={CARD}>
      <h2 id="phone-pair" className={H2}>
        Connect to your PC
      </h2>
      {denied && (
        <div className="mt-4">
          <Notice>{LOCAL_NETWORK_DENIED}</Notice>
        </div>
      )}

      {step.kind === 'start' && (
        <>
          <p className="mt-2 text-base text-muted">On your PC, press Connect your phone. Then look for it here.</p>
          <div className="mt-5 flex flex-wrap items-center gap-3">
            <button type="button" onClick={() => void find()} className={btnPrimary}>
              Find my PC
            </button>
            <button type="button" onClick={() => setStep({ kind: 'address' })} className={btnLinkText}>
              Type the PC&apos;s address
            </button>
          </div>
        </>
      )}

      {step.kind === 'searching' && (
        <p role="status" className="mt-3 text-base text-muted">
          Looking for your PC
        </p>
      )}

      {step.kind === 'found' && (
        <>
          <p className="mt-2 text-base text-muted">Choose your PC.</p>
          <ul className="mt-4 flex flex-col gap-2">
            {step.list.map((pc) => (
              <li key={pc.id}>
                <button
                  type="button"
                  onClick={() => {
                    setCode('');
                    setPairError(null);
                    setStep({ kind: 'code', address: pc.address, name: pc.name, typed: false });
                  }}
                  className="flex min-h-11 w-full items-center justify-between gap-3 rounded-lg border border-fieldEdge bg-field px-4 text-left text-base text-text hover:bg-line"
                >
                  <span className="min-w-0 truncate">{pc.name}</span>
                  <span className="shrink-0 text-sm text-muted">{pc.address}</span>
                </button>
              </li>
            ))}
          </ul>
          <div className="mt-5 flex flex-wrap items-center gap-3">
            <button type="button" onClick={() => void find()} className={btnSecondary}>
              Try again
            </button>
            <button type="button" onClick={() => setStep({ kind: 'address' })} className={btnLinkText}>
              Type the PC&apos;s address
            </button>
          </div>
        </>
      )}

      {step.kind === 'none' && (
        <>
          <p className="mt-2 text-base font-medium text-text">No PC found.</p>
          <ul className="mt-3 flex list-disc flex-col gap-1 pl-5 text-base text-muted">
            <li>Is the PC on, with Fanfiction Archive open there?</li>
            <li>Did you press Connect your phone on the PC?</li>
            <li>Are the phone and the PC on the same Wi-Fi?</li>
          </ul>
          <div className="mt-5 flex flex-wrap items-center gap-3">
            <button type="button" onClick={() => void find()} className={btnPrimary}>
              Try again
            </button>
            <button type="button" onClick={() => setStep({ kind: 'address' })} className={btnLinkText}>
              Type the PC&apos;s address
            </button>
          </div>
        </>
      )}

      {step.kind === 'address' && (
        <form
          className="mt-4 flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault();
            const address = typedAddress.trim();
            if (!address) return;
            setCode('');
            setPairError(null);
            setStep({ kind: 'code', address, name: null, typed: true });
          }}
        >
          <label className="flex flex-col gap-2">
            <span className={LABEL}>The PC&apos;s address</span>
            <input
              className={fieldCls}
              inputMode="decimal"
              placeholder="192.168.1.20"
              value={typedAddress}
              onChange={(e) => setTypedAddress(e.target.value)}
            />
          </label>
          <div className="flex flex-wrap gap-2">
            <button type="submit" disabled={typedAddress.trim() === ''} className={btnPrimary}>
              Next
            </button>
            <button type="button" onClick={() => setStep({ kind: 'start' })} className={btnSecondary}>
              Back
            </button>
          </div>
        </form>
      )}

      {step.kind === 'code' && (
        <form className="mt-4 flex flex-col gap-3" onSubmit={(e) => void connect(e)}>
          <p className="truncate text-base text-muted">{step.name ? `Connecting to ${step.name}.` : `Connecting to ${step.address}.`}</p>
          <label className="flex flex-col gap-2">
            <span className={LABEL}>Code from your PC</span>
            <input
              className={`${fieldCls} tabular-nums tracking-widest`}
              inputMode="numeric"
              autoComplete="one-time-code"
              placeholder="482 913"
              value={codeGroups(code)}
              onChange={(e) => setCode(e.target.value.replace(/\D/g, '').slice(0, 6))}
            />
          </label>
          {pairError && <Notice>{pairError}</Notice>}
          <div className="flex flex-wrap gap-2">
            <button type="submit" disabled={code.length !== 6 || connecting} className={btnPrimary}>
              Connect
            </button>
            <button type="button" onClick={() => setStep({ kind: 'start' })} className={btnSecondary}>
              Back
            </button>
          </div>
        </form>
      )}
    </section>
  );
}
