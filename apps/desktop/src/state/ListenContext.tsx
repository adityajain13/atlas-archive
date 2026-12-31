import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api } from '../api';
import type { ListenShell } from '../api/backend';
import type { ListenAct, ListenNow, ListenReady } from '../api/types';
import { VoiceDialog } from '../components/VoiceDialog';
import { errorText } from '../lib/errors';
import { recall, remember } from '../lib/remember';

const SPEED = 'atlas-listen-speed';
const SAVED = 'atlas-listen-saved';
const SPEEDS = [0.9, 1, 1.1, 1.25, 1.5];
// How often the place is saved while a fic is read aloud.
const SAVE_MS = 8000;

interface At {
  chapter: number;
  block: number;
  char: number;
}

interface ListenState {
  // Whether this app can read aloud: only the phone.
  can: boolean;
  now: ListenNow;
  // It is reading, is paused, or is about to begin.
  on: boolean;
  speed: number;
  nextSpeed: () => void;
  start: (ficId: number, at: At) => Promise<void>;
  act: (what: ListenAct) => void;
}

const STOPPED: ListenNow = { state: 'stopped' };
const ListenCtx = createContext<ListenState>({ can: false, now: STOPPED, on: false, speed: 1, nextSpeed: () => {}, start: async () => {}, act: () => {} });
export const useListen = () => useContext(ListenCtx);

// What is read aloud, wherever the person is in the app, and the place in it, which is saved as when they read.
export function ListenProvider({ children }: { children: ReactNode }) {
  const [shell, setShell] = useState<ListenShell | null>(null);
  const [now, setNow] = useState<ListenNow>(STOPPED);
  const [speed, setSpeed] = useState(() => recall(SPEED, 1, (v): v is number => SPEEDS.includes(v as number)));
  // The fic that waits for the voice to be downloaded.
  const [asked, setAsked] = useState<{ ready: ListenReady; at: At } | null>(null);
  const savedAt = useRef(0);
  const speedNow = useRef(speed);
  speedNow.current = speed;

  useEffect(() => {
    void api.listenShell().then(
      (s) => {
        setShell(s);
        if (!s) return;
        setNow(s.now());
        // The app may have been closed while the voice went on.
        const p = s.place();
        if (p && p.at > recall(SAVED, 0, (v): v is number => typeof v === 'number')) {
          void api.readerSaveSpot(p.fic, { chapter: p.chapter, block: p.block, char: p.char, text: '' }, p.atEnd).then(
            () => remember(SAVED, p.at),
            () => {},
          );
        }
      },
      () => {},
    );
  }, []);

  useEffect(() => {
    if (!shell) return;
    return shell.onChanged((n) => {
      setNow(n);
      if (n.fic === undefined || n.chapter === undefined || n.block === undefined) return;
      const time = Date.now();
      if (n.state === 'playing' && time - savedAt.current < SAVE_MS) return;
      savedAt.current = time;
      void api.readerSaveSpot(n.fic, { chapter: n.chapter, block: n.block, char: n.char ?? 0, text: '' }, n.state === 'ended').then(
        () => remember(SAVED, time),
        () => {},
      );
    });
  }, [shell]);

  const begin = useCallback(
    (path: string, voice: string, at: At) => {
      setNow({ state: 'loading' });
      shell?.start({ path, voice }, at, speedNow.current);
    },
    [shell],
  );
  const start = useCallback(
    async (ficId: number, at: At) => {
      if (!shell) return;
      const ready = await shell.prepare(ficId);
      if (ready.voice) begin(ready.path, ready.voice, at);
      else setAsked({ ready, at });
    },
    [shell, begin],
  );
  const nextSpeed = useCallback(() => {
    const next = SPEEDS[(SPEEDS.indexOf(speedNow.current) + 1) % SPEEDS.length];
    setSpeed(next);
    remember(SPEED, next);
    shell?.speed(next);
  }, [shell]);

  const value = useMemo<ListenState>(
    () => ({
      can: shell !== null,
      now,
      on: now.state === 'playing' || now.state === 'paused' || now.state === 'loading',
      speed,
      nextSpeed,
      start,
      act: (what) => shell?.act(what),
    }),
    [shell, now, speed, nextSpeed, start],
  );
  return (
    <ListenCtx.Provider value={value}>
      {children}
      {asked && shell && (
        <VoiceDialog
          shell={shell}
          ready={asked.ready}
          onClose={() => setAsked(null)}
          onVoice={(voice) => {
            setAsked(null);
            try {
              begin(asked.ready.path, voice, asked.at);
            } catch (e) {
              setNow({ state: 'failed', problem: errorText(e, 'This fic could not be read aloud. Try again.') });
            }
          }}
        />
      )}
    </ListenCtx.Provider>
  );
}
