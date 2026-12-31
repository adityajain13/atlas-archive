// The bridge the Android shell adds to the page before its scripts run (a JavascriptInterface). Its methods are
// synchronous and take plain values. The shell also sends window events: atlas-incoming, atlas-copying, atlas-saved, atlas-links, atlas-site, atlas-site-cancelled, atlas-local-network.
export {};

declare global {
  interface AtlasAndroidBridge {
    pickFiles(): void;
    pickFolder(): void;
    openBook(path: string): boolean;
    shareBook(path: string): void;
    saveBook(path: string, name: string): void;
    // Site window (spec-links.md). siteRead answers later with the 'atlas-site' event.
    siteOpen(url: string, title: string): void;
    siteRead(script: string): void;
    siteShow(show: boolean): void;
    siteClose(): void;
    // Progress in a notification, which also keeps the app going out of sight until workEnd. The shell sends
    // 'atlas-tick' every second in between, and 'atlas-cancel-all' when the notification's Cancel is pressed.
    workUpdate(title: string, text: string, needsYou: boolean): void;
    workEnd(text: string): void;
    // Text shared from other apps, joined by newlines; '' when none. Clears what it returns.
    takeLinks(): string;
    // Sync (Android 17 and later): asks before the app may reach the PC. Answers with the window event
    // 'atlas-local-network', detail "granted" or "denied". Optional: older shells do not have it.
    askLocalNetwork?(): void;
    // Reader (spec-reader.md): keeps the screen on and colours the system bars to the theme. Optional: older shells
    // do not have it.
    reading?(on: boolean, theme: string): void;
    // While reading, the page also has the strip beside the camera. This is its height in CSS pixels; the event
    // 'atlas-inset' says that it changed. Optional.
    topInset?(): number;
    // Font files: the picker answers through take_incoming, the same as pickFiles. Optional.
    pickFonts?(): void;
    // Opens an http or https page in the phone's browser. Returns false when no app takes it. Optional.
    openUrl?(url: string): boolean;
    // Sync at home without the app: a job that runs when the phone is on a Wi-Fi. Setting it starts or stops the job. Optional.
    // A longer sync, in the same notification: the app keeps going out of sight until syncEnd. Optional.
    syncUpdate?(title: string, text: string): void;
    syncEnd?(): void;
    homeSyncOn?(): boolean;
    homeSync?(on: boolean): void;
    // Reading aloud. listen starts it: the file with the words, the folder of the voice, and where to begin. The state is
    // JSON (ListenNow), also in the event 'atlas-listen'; voiceGet answers with 'atlas-voice' (VoiceStep). Optional.
    listen?(path: string, voice: string, chapter: number, block: number, char: number, speed: number): boolean;
    listenDo?(what: string): void;
    listenSpeed?(speed: number): void;
    listenState?(): string;
    listenPlace?(): string;
    voiceGet?(url: string, bytes: number): void;
    // The one Wi-Fi it keeps to, as JSON: { name, allowed, location }. homeWifiPick takes the Wi-Fi the phone is on, and
    // homeWifiAllow asks for the location all the time, which Android wants before a closed app may see a Wi-Fi's name.
    // Both answer with the window event 'atlas-home-wifi'. Optional.
    homeWifi?(): string;
    homeWifiPick?(): void;
    homeWifiAllow?(): void;
    homeWifiClear?(): void;
  }

  interface Window {
    AtlasAndroid?: AtlasAndroidBridge;
    // Set by lib/backStack.ts. The shell calls it on the back button and goes back only when it returns false.
    __atlasBack?: () => boolean;
  }
}
