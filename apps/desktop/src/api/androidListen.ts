import { invoke } from '@tauri-apps/api/core';
import type { ListenShell } from './backend';
import type { ListenNow, ListenPlace, ListenReady, VoiceStep } from './types';

function parse<T>(text: string | undefined): T | null {
  try {
    return text ? (JSON.parse(text) as T) : null;
  } catch {
    return null;
  }
}

function listen<T>(event: string, cb: (value: T) => void): () => void {
  const heard = (e: Event) => {
    const value = parse<T>(String((e as CustomEvent<unknown>).detail));
    if (value) cb(value);
  };
  window.addEventListener(event, heard);
  return () => window.removeEventListener(event, heard);
}

// Reading aloud through the phone's shell. Null with a shell that does not have it.
export function androidListen(shell: AtlasAndroidBridge | undefined): ListenShell | null {
  if (typeof shell?.listen !== 'function') return null;
  return {
    prepare: (id) => invoke<ListenReady>('listen_prepare', { id }),
    start(ready, at, speed) {
      if (!shell.listen?.(ready.path, ready.voice, at.chapter, at.block, at.char, speed)) throw new Error('This fic could not be read aloud. Try again.');
    },
    act: (what) => shell.listenDo?.(what),
    speed: (x) => shell.listenSpeed?.(x),
    now: () => parse<ListenNow>(shell.listenState?.()) ?? { state: 'stopped' },
    place: () => parse<ListenPlace>(shell.listenPlace?.()),
    onChanged: (cb) => listen<ListenNow>('atlas-listen', cb),
    voiceGet: (url, bytes) => shell.voiceGet?.(url, bytes),
    onVoice: (cb) => listen<VoiceStep>('atlas-voice', cb),
    voiceUnpack: () => invoke<string>('voice_unpack'),
  };
}
