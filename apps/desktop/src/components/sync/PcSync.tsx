import { useState } from 'react';
import { api } from '../../api';
import type { SyncState } from '../../api/types';
import { Switch } from '../Switch';
import { btnPrimary, btnSecondary } from '../ui';
import { errorText } from '../../lib/errors';
import { codeDigits, codeGroups } from '../../lib/sync';
import { useNow } from '../../lib/useNow';
import { useSync } from '../../state/SyncContext';
import { CARD, H2 } from './styles';
import { NameCard, PeerCard } from './DeviceCards';

// The PC: a code for the phone, the list of phones, and the settings for waiting in the tray.
export function PcSync({ state, onError }: { state: SyncState; onError: (m: string | null) => void }) {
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
