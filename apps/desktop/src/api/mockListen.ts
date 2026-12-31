import type { ListenShell } from './backend';
import type { ListenNow, VoiceStep } from './types';

// A pretend voice for the browser: ?listen=1 has it, ?listen=get has to download it first. It says forty letters of each
// paragraph in a second and goes on to the next.
export function createMockListen(titleOf: (id: number) => string): ListenShell | null {
  const mode = new URLSearchParams(typeof window === 'undefined' ? '' : window.location.search).get('listen');
  if (!mode) return null;
  let has = mode !== 'get';
  let now: ListenNow = { state: 'stopped' };
  let timer: ReturnType<typeof setInterval> | undefined;
  const heard = new Set<(n: ListenNow) => void>();
  const voice = new Set<(s: VoiceStep) => void>();
  const say = (next: Partial<ListenNow>) => {
    now = { ...now, ...next };
    heard.forEach((cb) => cb(now));
  };
  const step = (by: number) => say({ block: Math.max(0, (now.block ?? 0) + by), char: 0, len: 40 });
  const go = () => {
    clearInterval(timer);
    timer = setInterval(() => step(1), 1000);
    say({ state: 'playing' });
  };
  return {
    prepare: async (id) => ({ path: String(id), voice: has ? 'voice' : null, url: '', bytes: 67_212_349 }),
    start(ready, at) {
      now = { state: 'loading' };
      say({});
      setTimeout(() => {
        const fic = Number(ready.path);
        now = { state: 'playing', fic, title: titleOf(fic), ...at, len: 40 };
        go();
      }, 500);
    },
    act(what) {
      if (what === 'back' || what === 'on') return step(what === 'on' ? 1 : -1);
      if (what === 'play') return go();
      clearInterval(timer);
      say({ state: what === 'pause' ? 'paused' : 'stopped' });
    },
    speed() {},
    now: () => now,
    place: () => null,
    onChanged(cb) {
      heard.add(cb);
      return () => void heard.delete(cb);
    },
    voiceGet(_url, total) {
      let done = 0;
      const t = setInterval(() => {
        done = Math.min(total, done + total / 12);
        voice.forEach((cb) => cb({ done, total }));
        if (done < total) return;
        clearInterval(t);
        voice.forEach((cb) => cb({ ok: true }));
      }, 150);
    },
    onVoice(cb) {
      voice.add(cb);
      return () => void voice.delete(cb);
    },
    async voiceUnpack() {
      await new Promise((r) => setTimeout(r, 900));
      has = true;
      return 'voice';
    },
  };
}
