import { useState } from 'react';
import { KoboCard } from '../components/KoboCard';
import { Loading } from '../components/Loading';
import { SettingsBack } from '../components/SettingsBack';
import { Notice } from '../components/Notice';
import { btnSecondary } from '../components/ui';
import { isAndroid } from '../lib/platform';
import { useSync } from '../state/SyncContext';
import { Asks } from '../components/sync/RemovalAsks';
import { PcSync } from '../components/sync/PcSync';
import { PhoneSync } from '../components/sync/PhoneSync';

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
