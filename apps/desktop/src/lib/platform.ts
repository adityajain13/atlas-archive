// Where the app is running. Tauri is there on desktop and on the phone; the Android shell also adds its bridge.

export function hasTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

// True inside the Android shell. The shell adds its bridge before the page's scripts run, so this is settled from the
// first line of code.
export function isAndroid(): boolean {
  return typeof window !== 'undefined' && 'AtlasAndroid' in window;
}

// The phone's bridge. Throws when it is not there, which only happens if a caller checks isAndroid() wrongly.
export function androidBridge(): AtlasAndroidBridge {
  const bridge = typeof window !== 'undefined' ? window.AtlasAndroid : undefined;
  if (!bridge) throw new Error('The phone bridge is not available.');
  return bridge;
}

// Any shell that can answer a command: the desktop window, or the phone.
export function hasNativeShell(): boolean {
  return hasTauri() || isAndroid();
}
