// The bridge the Android shell adds to the page before its scripts run (a JavascriptInterface). Its methods are
// synchronous and take plain values. The shell also sends window events: atlas-incoming, atlas-copying, atlas-saved.
export {};

declare global {
  interface AtlasAndroidBridge {
    pickFiles(): void;
    pickFolder(): void;
    openBook(path: string): boolean;
    shareBook(path: string): void;
    saveBook(path: string, name: string): void;
  }

  interface Window {
    AtlasAndroid?: AtlasAndroidBridge;
    // Set by lib/backStack.ts. The shell calls it on the back button and goes back only when it returns false.
    __atlasBack?: () => boolean;
  }
}
