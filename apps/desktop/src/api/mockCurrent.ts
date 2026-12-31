// The browser mock for keeping fics current, the list of fics still to get (with PDFs waiting for a link), and the
// Kobo. The same answers the Rust half gives, kept in memory: a check adds two chapters the first time it runs for a
// fic, and the Kobo copies a fixed number of books over a few seconds.
import type { BackupView, CheckReason, CheckStep, DueCheck, KoboView, Wanted } from './types';

interface MockFic {
  id: number;
  title: string;
  site: 'ao3' | 'ffnet' | 'other';
  ongoing: boolean;
  url: string;
}

interface CurrentDeps {
  ficsForChecks: () => MockFic[];
  // Adds chapters to a fic in the mock library and reports the new count.
  addChapters: (id: number, n: number) => void;
  // Makes a PDF into a new fic and returns its id.
  pdfToFic: (title: string) => number;
  changed: () => void;
}

const SEED_WANTED: Wanted[] = [
  { key: 'ffnet-901', url: 'https://www.fanfiction.net/s/901/1/', site: 'ffnet', title: 'Invented Harbour Lights', from: 'link', state: 'waiting', reason: null, has_pdf: false },
  { key: 'pdf-token-a1', url: null, site: null, title: 'Old Printout, Scan 3', from: 'pdf', state: 'no_link', reason: null, has_pdf: true },
  { key: 'ffnet-902', url: 'https://www.fanfiction.net/s/902/1/', site: 'ffnet', title: 'Invented Orchard Road', from: 'pdf', state: 'failed', reason: 'FF.net asked us to slow down. It will be tried again later.', has_pdf: true },
];

export function createMockCurrent(deps: CurrentDeps) {
  const checked = new Set<number>();
  // Sites that asked to rest. The mock never sets one, so the queue never waits on a site here.
  const resting = new Map<string, number>();
  // The seeded entries only show with ?wanted in the address, so the first screen of the mock is the usual paste box.
  const params = typeof window !== 'undefined' ? new URLSearchParams(window.location.search) : new URLSearchParams();
  const seeded = params.has('wanted');
  // ?wanted=330 makes a long list of waiting fics, and holds it (the mock queue does not start them), so the sheet can be
  // looked at with a full list.
  const bulk = Math.max(0, Math.min(2000, Number(params.get('wanted')) || 0));
  const holdQueue = bulk > 0;
  const bulkList: Wanted[] = Array.from({ length: bulk }, (_, i) => ({
    key: `ffnet-${2000 + i}`,
    url: `https://www.fanfiction.net/s/${2000 + i}/1/`,
    site: 'ffnet' as const,
    title: `Invented Story ${String(i + 1).padStart(3, '0')}`,
    from: 'pdf' as const,
    state: 'waiting' as const,
    reason: null,
    has_pdf: true,
  }));
  let wanted: Wanted[] = bulk > 0 ? bulkList : (seeded ? SEED_WANTED : []).map((w) => ({ ...w }));
  let nextPdfFic = 950;
  const wantedListeners = new Set<() => void>();
  // ?backup=on | problem shows a folder that is set, with a last backup or one that did not work.
  const backupMode = params.get('backup');
  let backup: BackupView = {
    folder: backupMode ? 'D:\\Backups\\Fics' : null,
    last_at: backupMode ? Date.now() / 1000 - 3 * 86400 : null,
    last_bytes: backupMode ? 181_000_000 : null,
    running: false,
    problem: backupMode === 'problem' ? 'The backup folder is not there.' : null,
  };
  const backupListeners = new Set<() => void>();
  const setBackup = (next: Partial<BackupView>) => {
    backup = { ...backup, ...next };
    backupListeners.forEach((cb) => cb());
  };
  const makeBackup = () => {
    setBackup({ running: true, problem: null });
    setTimeout(() => setBackup({ running: false, last_at: Date.now() / 1000, last_bytes: 183_000_000 }), 1500);
  };
  const koboListeners = new Set<() => void>();
  const tickListeners = new Set<() => void>();
  // ?kobo=off | copying | done | problem shows each state of the Kobo card; the default is connected and idle.
  const koboMode = params.get('kobo');
  let kobo: KoboView = { connected: koboMode !== 'off', name: koboMode === 'off' ? null : 'Sample Kobo', running: koboMode === 'copying', done: koboMode === 'copying' ? 14 : 0, total: koboMode === 'copying' ? 200 : 0, last: null, problem: koboMode === 'problem' ? 'Most fics on the Kobo are not in this library, so nothing was removed.' : null };
  if (koboMode === 'done') kobo.last = { at: new Date().toISOString(), written: 212, removed: 0, failed: 0 };
  let koboTimer: ReturnType<typeof setTimeout> | null = null;

  const emitWanted = () => wantedListeners.forEach((cb) => cb());
  const emitKobo = () => koboListeners.forEach((cb) => cb());
  const setKobo = (next: KoboView) => {
    kobo = next;
    emitKobo();
  };

  const dueFor = (f: MockFic): DueCheck => ({ fic_id: f.id, site: f.site === 'ao3' ? 'ao3' : 'ffnet', url: f.url, title: f.title });

  return {
    async checksDue(paired: boolean): Promise<DueCheck[]> {
      // Most of the time nothing is due. The mock makes the first ongoing fic due once per session so the queue can be watched.
      if (paired) return [];
      return deps
        .ficsForChecks()
        .filter((f) => f.ongoing && (f.site === 'ao3' || f.site === 'ffnet') && !checked.has(f.id))
        .slice(0, 1)
        .map(dueFor);
    },
    async checkNow(id: number): Promise<DueCheck> {
      const f = deps.ficsForChecks().find((x) => x.id === id);
      if (!f || (f.site !== 'ao3' && f.site !== 'ffnet')) throw new Error('This fic has no page to check.');
      return dueFor(f);
    },
    async checkPage(id: number, _pageUrl: string, _html: string): Promise<CheckStep> {
      const first = !checked.has(id);
      checked.add(id);
      if (first) {
        deps.addChapters(id, 2);
        deps.changed();
        return { next_url: null, wait_ms: 0, done: { result: 'added', added: 2 } };
      }
      return { next_url: null, wait_ms: 0, done: { result: 'same', added: 0 } };
    },
    async checkFailed(_id: number, reason: CheckReason): Promise<void> {
      if (reason === 'missing') deps.changed();
    },
    async onChecksTick(cb: () => void) {
      tickListeners.add(cb);
      return () => {
        tickListeners.delete(cb);
      };
    },
    async wantedList(): Promise<Wanted[]> {
      return wanted.map((w) => ({ ...w }));
    },
    async wantedNext(skip: string[], rest: string[]): Promise<Wanted | null> {
      if (holdQueue) return null;
      const now = Date.now();
      const next = wanted.find((w) => w.state === 'waiting' && !skip.includes(w.key) && !rest.includes(w.site ?? '') && (!w.site || (resting.get(w.site) ?? 0) < now));
      return next ? { ...next } : null;
    },
    async wantedDone(key: string) {
      wanted = wanted.filter((w) => w.key !== key);
      emitWanted();
    },
    async wantedFailed(key: string, reason: string, gone: boolean) {
      const w = wanted.find((x) => x.key === key);
      if (!w) return { usedPdf: null };
      if (gone && w.has_pdf) {
        const id = nextPdfFic++;
        wanted = wanted.filter((x) => x.key !== key);
        emitWanted();
        deps.changed();
        return { usedPdf: id };
      }
      wanted = wanted.map((x) => (x.key === key ? { ...x, state: gone ? 'gone' : 'failed', reason } : x));
      emitWanted();
      return { usedPdf: null };
    },
    // A file with no link was added.
    noLinkPdf(token: string, title: string) {
      wanted = [...wanted, { key: `pdf-${token}`, url: null, site: null, title, from: 'pdf', state: 'no_link', reason: null, has_pdf: true }];
      emitWanted();
    },
    async wantedLink(key: string, url: string): Promise<Wanted> {
      const w = wanted.find((x) => x.key === key);
      if (!w) throw new Error('That fic is no longer waiting. Add the file again.');
      const m = /fanfiction\.net\/s\/(\d+)/.exec(url);
      if (!m && !/archiveofourown\.org\/works\/\d+/.test(url)) throw new Error('That is not an AO3 or FF.net fic link.');
      const updated: Wanted = { ...w, url, site: m ? 'ffnet' : 'ao3', key: m ? `ffnet-${m[1]}` : w.key, state: 'waiting', reason: null };
      wanted = wanted.map((x) => (x.key === key ? updated : x));
      emitWanted();
      return { ...updated };
    },
    async foundElsewhere(_ficId: number, url: string) {
      if (!/fanfiction\.net\/s\/\d+|archiveofourown\.org\/works\/\d+/.test(url)) throw new Error('That is not an AO3 or FF.net fic link.');
    },
    async wantedUsePdf(key: string): Promise<number> {
      const w = wanted.find((x) => x.key === key);
      if (!w || !w.has_pdf) throw new Error('There is no PDF for this entry.');
      const id = nextPdfFic++;
      wanted = wanted.filter((x) => x.key !== key);
      emitWanted();
      deps.changed();
      return id;
    },
    async wantedRemove(key: string) {
      wanted = wanted.filter((x) => x.key !== key);
      emitWanted();
    },
    async wantedRetry() {
      wanted = wanted.map((x) => (x.state === 'failed' ? { ...x, state: 'waiting', reason: null } : x));
      emitWanted();
    },
    async onWantedChanged(cb: () => void) {
      wantedListeners.add(cb);
      return () => {
        wantedListeners.delete(cb);
      };
    },
    async backupState(): Promise<BackupView> {
      return { ...backup };
    },
    async backupNow() {
      makeBackup();
    },
    async backupPickFolder() {
      setBackup({ folder: 'D:\\Backups\\Fics' });
      makeBackup();
      return true;
    },
    async backupOff() {
      setBackup({ folder: null, last_at: null, last_bytes: null });
    },
    async onBackupChanged(cb: () => void) {
      backupListeners.add(cb);
      return () => void backupListeners.delete(cb);
    },
    async restorePick() {
      return { path: 'D:\\Backups\\Fics\\Fanfiction Archive backup 2026-12-24 09.12.zip', bytes: 181_000_000, fics: 312, missing: 0 };
    },
    async restoreStart() {
      window.location.reload();
    },
    async restoreDrop() {},
    async koboState(): Promise<KoboView> {
      return { ...kobo, last: kobo.last ? { ...kobo.last } : null };
    },
    async koboSync() {
      if (koboTimer || !kobo.connected) return;
      setKobo({ ...kobo, running: true, done: 0, total: 200, problem: null });
      const step = () => {
        const done = Math.min(kobo.total, kobo.done + 20);
        if (done < kobo.total) {
          setKobo({ ...kobo, done });
          koboTimer = setTimeout(step, 250);
          return;
        }
        koboTimer = null;
        setKobo({ ...kobo, running: false, done, last: { at: new Date().toISOString(), written: done, removed: 0, failed: 0 } });
      };
      koboTimer = setTimeout(step, 250);
    },
    async koboCancel() {
      if (koboTimer) clearTimeout(koboTimer);
      koboTimer = null;
      setKobo({ ...kobo, running: false });
    },
    async onKoboChanged(cb: () => void) {
      koboListeners.add(cb);
      return () => {
        koboListeners.delete(cb);
      };
    },
  };
}
