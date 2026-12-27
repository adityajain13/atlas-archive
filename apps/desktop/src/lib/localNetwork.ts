// Android 17 asks before the app may reach devices on the network. The shell answers with the window event
// 'atlas-local-network' (detail "granted" or "denied"), at once when no question is needed. A shell without the method,
// and the browser, carry on as granted.
export const LOCAL_NETWORK_DENIED = 'Android is not letting the app reach your PC. Allow nearby devices for Fanfiction Archive in Android\'s settings, then try again.';

export function askLocalNetwork(): Promise<boolean> {
  const bridge = typeof window !== 'undefined' ? window.AtlasAndroid : undefined;
  if (!bridge || typeof bridge.askLocalNetwork !== 'function') return Promise.resolve(true);
  return new Promise<boolean>((resolve) => {
    const onAnswer = (e: Event) => {
      window.removeEventListener('atlas-local-network', onAnswer);
      resolve((e as CustomEvent<unknown>).detail === 'granted');
    };
    window.addEventListener('atlas-local-network', onAnswer);
    try {
      bridge.askLocalNetwork?.();
    } catch {
      window.removeEventListener('atlas-local-network', onAnswer);
      resolve(true);
    }
  });
}
