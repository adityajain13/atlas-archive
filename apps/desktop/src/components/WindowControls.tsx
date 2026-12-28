import { useEffect, useState } from 'react';
import { hasTauri, isAndroid } from '../lib/platform';

// The window's own minimise, maximise and close buttons. The window has no system title bar,
// so these sit in the app's header. Only the PC window shows them; the plain browser shows them
// when the page is opened with ?windowControls, so they can be looked at without the desktop shell.
export function showsWindowControls(): boolean {
  if (typeof window === 'undefined') return false;
  if (isAndroid()) return false;
  if (hasTauri()) return true;
  return new URLSearchParams(window.location.search).has('windowControls');
}

type WindowHandle = {
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  close(): Promise<void>;
  isMaximized(): Promise<boolean>;
  onResized(cb: () => void): Promise<() => void>;
};

// The Tauri window API is loaded only inside the desktop shell, so the plain browser never imports it.
async function currentWindow(): Promise<WindowHandle | null> {
  if (!hasTauri()) return null;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  return getCurrentWindow();
}

const BUTTON =
  'flex w-[46px] shrink-0 items-center justify-center text-muted hover:bg-white/10 hover:text-text focus-visible:outline focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-mossLight';

function Icon({ d }: { d: string }) {
  return (
    <svg width="16" height="16" viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="0.85" aria-hidden="true">
      <path d={d} />
    </svg>
  );
}

export function WindowControls({ onMaximised }: { onMaximised?: (v: boolean) => void }) {
  const [maximised, setMaximised] = useState(false);
  useEffect(() => onMaximised?.(maximised), [maximised, onMaximised]);
  const [win, setWin] = useState<WindowHandle | null>(null);

  useEffect(() => {
    let off: (() => void) | undefined;
    let live = true;
    currentWindow().then(async (w) => {
      if (!w || !live) return;
      setWin(w);
      setMaximised(await w.isMaximized());
      off = await w.onResized(() => {
        w.isMaximized().then((v) => live && setMaximised(v));
      });
    });
    return () => {
      live = false;
      off?.();
    };
  }, []);

  const act = (fn: (w: WindowHandle) => Promise<void>) => {
    if (win) void fn(win);
  };

  return (
    <div className="flex shrink-0 self-stretch items-stretch" data-window-controls>
      <button type="button" className={BUTTON} aria-label="Minimise window" title="Minimise" onClick={() => act((w) => w.minimize())}>
        <Icon d="M1 5.5h8" />
      </button>
      <button
        type="button"
        className={BUTTON}
        aria-label={maximised ? 'Restore window' : 'Maximise window'}
        title={maximised ? 'Restore' : 'Maximise'}
        onClick={() => act((w) => w.toggleMaximize())}
      >
        {maximised ? <Icon d="M2.5 3.5h5v5h-5zM3.5 3.5v-2h5v5h-1" /> : <Icon d="M1.5 1.5h7v7h-7z" />}
      </button>
      <button
        type="button"
        className={`${BUTTON} hover:bg-warn hover:text-ink`}
        aria-label="Close window"
        title="Close"
        onClick={() => act((w) => w.close())}
      >
        <Icon d="M1.5 1.5l7 7M8.5 1.5l-7 7" />
      </button>
    </div>
  );
}
