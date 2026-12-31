import { useState, type FormEvent } from 'react';
import { api } from '../../api';
import type { FoundPc, SyncState } from '../../api/types';
import { Notice } from '../Notice';
import { btnLinkText, btnPrimary, btnSecondary, fieldCls } from '../ui';
import { errorText } from '../../lib/errors';
import { askLocalNetwork, LOCAL_NETWORK_DENIED } from '../../lib/localNetwork';
import { codeGroups, PC_NOT_FOUND } from '../../lib/sync';
import { useSync } from '../../state/SyncContext';
import { CARD, H2, LABEL } from './styles';
import { NameCard, PeerCard } from './DeviceCards';
import { HomeCard } from './HomeWifi';

type PhoneStep =
  | { kind: 'start' }
  | { kind: 'searching' }
  | { kind: 'found'; list: FoundPc[] }
  | { kind: 'none' }
  | { kind: 'address' }
  | { kind: 'code'; address: string; name: string | null; typed: boolean };

// The phone before it is paired: find a PC, or type its address, then the code from the PC.
export function PhoneSync({ state, onError }: { state: SyncState; onError: (m: string | null) => void }) {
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
