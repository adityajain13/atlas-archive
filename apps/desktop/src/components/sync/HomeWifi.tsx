import { useCallback, useEffect, useState } from 'react';
import type { HomeWifi, HomeWifiPick } from '../../api/backend';
import { api } from '../../api';
import { Switch } from '../Switch';
import { Notice } from '../Notice';
import { btnLinkText, btnSecondary } from '../ui';
import { errorText } from '../../lib/errors';
import { CARD, H2 } from './styles';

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
export function HomeCard({ onError }: { onError: (m: string | null) => void }) {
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
