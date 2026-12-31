import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api } from '../api';
import type { ImportOutcome, ImportProgress } from '../api/types';
import { useSubscription } from '../lib/useSubscription';
import { errorText } from '../lib/errors';
import { ImportQueue } from '../lib/importQueue';
import { hasNativeShell } from '../lib/platform';
import { useLibrary } from './LibraryContext';

interface ImportState {
  sheetOpen: boolean;
  openSheet: () => void;
  closeSheet: () => void;
  running: boolean;
  progress: ImportProgress | null;
  results: ImportOutcome[] | null;
  error: string | null;
  // onDone gets this batch's outcomes instead of the results sheet (a fetched fic reports to its own row).
  start: (paths: string[], onDone?: (results: ImportOutcome[]) => void) => Promise<void>;
  cancel: () => void;
  dismissResults: () => void;
  dragging: boolean;
  // Files the phone is still copying in, before any import starts. Null when no copy is going on.
  copying: number | null;
  // Batches that arrived while an import ran and start when it ends.
  queued: number;
  // True while the running batch reports to somewhere else (a fetched fic), so the sheet does not show its progress.
  quiet: boolean;
  // The person has read what they are adding: it comes in as Read. Off again when the sheet closes.
  asRead: boolean;
  setAsRead: (on: boolean) => void;
}

const ImportCtx = createContext<ImportState | null>(null);

// One import at a time. It keeps running when its sheet is closed, and its state is shown in the top bar. A batch
// that arrives while one runs waits in a queue, and its results join the ones already shown.
export function ImportProvider({ children }: { children: ReactNode }) {
  const { reload } = useLibrary();
  const [sheetOpen, setSheetOpen] = useState(false);
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  const [results, setResults] = useState<ImportOutcome[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const [copying, setCopying] = useState<number | null>(null);
  const [queued, setQueued] = useState(0);
  const job = useRef<number | null>(null);
  const runningRef = useRef(false);
  const waiting = useRef(new ImportQueue());
  // Callbacks for batches that report elsewhere, keyed by the paths array that is queued.
  const doneFor = useRef(new WeakMap<string[], (results: ImportOutcome[]) => void>());
  const currentDone = useRef<((results: ImportOutcome[]) => void) | null>(null);
  const [quiet, setQuiet] = useState(false);
  const [asRead, setAsRead] = useState(false);
  const asReadNow = useRef(false);
  asReadNow.current = asRead;
  // The batches of files that were added as Read.
  const readFiles = useRef(new WeakSet<string[]>());
  const current = useRef<string[]>([]);
  // Results of the batches that have finished in the current chain, shown together when the chain ends.
  const carried = useRef<ImportOutcome[]>([]);

  const begin = useCallback(async (paths: string[], chained: boolean) => {
    runningRef.current = true;
    job.current = null;
    current.current = paths;
    currentDone.current = doneFor.current.get(paths) ?? null;
    setQuiet(currentDone.current !== null);
    setRunning(true);
    setCopying(null);
    setProgress({ job: 0, done: 0, total: paths.length, current: paths[0], finished: false, results: [] });
    if (!chained) setResults(null);
    setError(null);
    try {
      const id = await api.importPaths(paths);
      if (job.current === null) job.current = id;
    } catch (e) {
      runningRef.current = false;
      setRunning(false);
      setProgress(null);
      const reason = errorText(e, 'The files could not be added. Try again.');
      const failedOutcomes = (batch: string[]) => batch.map((name) => ({ kind: 'failed', name, reason }) satisfies ImportOutcome);
      // A batch that reports elsewhere hears about its failure, and so does each waiting one that is dropped with the chain.
      if (currentDone.current) {
        currentDone.current(failedOutcomes(paths));
        currentDone.current = null;
      }
      let dropped = waiting.current.next();
      while (dropped) {
        doneFor.current.get(dropped)?.(failedOutcomes(dropped));
        dropped = waiting.current.next();
      }
      setQuiet(false);
      setQueued(0);
      setError(reason);
      if (carried.current.length > 0) {
        setResults(carried.current);
        carried.current = [];
      }
    }
  }, []);

  const onProgress = useCallback(
    (p: ImportProgress) => {
      // The event can arrive before the command returns its job number. Only one import runs, so the first event owns it.
      if (job.current === null) job.current = p.job;
      if (p.job !== job.current) return;
      setProgress(p);
      if (!p.finished) return;
      runningRef.current = false;
      setRunning(false);
      const added = p.results.flatMap((r) => (r.kind === 'added' ? [r.fic_id] : []));
      if (readFiles.current.has(current.current) && added.length > 0) void api.setReadingStatus(added, 'read').then(reload, reload);
      else void reload();
      // A batch that reports elsewhere keeps its results out of the sheet.
      const done = currentDone.current;
      currentDone.current = null;
      setQuiet(false);
      const mine = done ? [] : p.results;
      if (done) done(p.results);
      const next = waiting.current.next();
      setQueued(waiting.current.size);
      if (next) {
        carried.current = [...carried.current, ...mine];
        void begin(next, true);
        return;
      }
      const all = [...carried.current, ...mine];
      carried.current = [];
      setResults(all.length > 0 ? all : null);
    },
    [reload, begin],
  );

  useSubscription(api.onImportProgress, onProgress);

  // A batch that arrives during an import waits for it to end, so nothing dropped or picked is lost.
  const start = useCallback(
    async (paths: string[], onDone?: (results: ImportOutcome[]) => void) => {
      if (paths.length === 0) return;
      if (onDone) doneFor.current.set(paths, onDone);
      else if (asReadNow.current) readFiles.current.add(paths);
      // Files have arrived, so any copy in progress is over.
      setCopying(null);
      if (runningRef.current) {
        waiting.current.push(paths);
        setQueued(waiting.current.size);
        return;
      }
      await begin(paths, false);
    },
    [begin],
  );

  const cancel = useCallback(() => {
    if (job.current !== null) void api.cancelImport(job.current);
  }, []);

  const dismissResults = useCallback(() => {
    setResults(null);
    setProgress(null);
  }, []);

  // Closing the finished sheet is the same as Done, so the next Add fics starts fresh. Results that still hold a
  // question (use the new copy or not) stay until they are answered or dismissed.
  const closeSheet = useCallback(() => {
    setSheetOpen(false);
    setAsRead(false);
    if (!runningRef.current && results && !results.some((r) => r.kind === 'newer_copy')) dismissResults();
  }, [results, dismissResults]);

  // The phone shell reports how many files it has copied so far. The sheet opens to show it.
  useEffect(() => {
    const onCopying = (e: Event) => {
      setCopying(Number((e as CustomEvent<unknown>).detail) || 0);
      setSheetOpen(true);
    };
    window.addEventListener('atlas-copying', onCopying);
    return () => window.removeEventListener('atlas-copying', onCopying);
  }, []);

  // Drops: a native shell reports the file paths itself. In a browser only the file names are known, and the mock takes those.
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    let depth = 0;
    const onDragEnter = (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes('Files')) return;
      depth += 1;
      setDragging(true);
    };
    const onDragLeave = () => {
      depth = Math.max(0, depth - 1);
      if (depth === 0) setDragging(false);
    };
    const onDragOver = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes('Files')) e.preventDefault();
    };
    const onDrop = (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes('Files')) return;
      e.preventDefault();
      depth = 0;
      setDragging(false);
      const names = Array.from(e.dataTransfer.files).map((f) => f.name);
      if (names.length) {
        setSheetOpen(true);
        void start(names);
      }
    };
    if (hasNativeShell()) {
      void api
        .onFileDrop((event) => {
          if (event.kind === 'enter') setDragging(true);
          else if (event.kind === 'leave') setDragging(false);
          else {
            setDragging(false);
            if (event.paths.length) {
              setSheetOpen(true);
              void start(event.paths);
            }
          }
        })
        .then((u) => {
          if (disposed) u();
          else unlisten = u;
        });
    } else {
      window.addEventListener('dragenter', onDragEnter);
      window.addEventListener('dragleave', onDragLeave);
      window.addEventListener('dragover', onDragOver);
      window.addEventListener('drop', onDrop);
    }
    return () => {
      disposed = true;
      unlisten?.();
      window.removeEventListener('dragenter', onDragEnter);
      window.removeEventListener('dragleave', onDragLeave);
      window.removeEventListener('dragover', onDragOver);
      window.removeEventListener('drop', onDrop);
    };
  }, [start]);

  const value = useMemo<ImportState>(
    () => ({
      sheetOpen,
      openSheet: () => setSheetOpen(true),
      closeSheet,
      running,
      progress,
      results,
      error,
      start,
      cancel,
      dismissResults,
      dragging,
      copying,
      queued,
      quiet,
      asRead,
      setAsRead,
    }),
    [sheetOpen, closeSheet, running, progress, results, error, start, cancel, dismissResults, dragging, copying, queued, quiet, asRead],
  );

  return <ImportCtx.Provider value={value}>{children}</ImportCtx.Provider>;
}

export function useImport(): ImportState {
  const ctx = useContext(ImportCtx);
  if (!ctx) throw new Error('useImport must be used inside ImportProvider');
  return ctx;
}
