import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api } from '../api';
import type { ImportOutcome, ImportProgress } from '../api/types';
import { errorText } from '../lib/errors';
import { useLibrary } from './LibraryContext';

interface ImportState {
  sheetOpen: boolean;
  openSheet: () => void;
  closeSheet: () => void;
  running: boolean;
  progress: ImportProgress | null;
  results: ImportOutcome[] | null;
  error: string | null;
  start: (paths: string[]) => Promise<void>;
  cancel: () => void;
  dismissResults: () => void;
  dragging: boolean;
}

const ImportCtx = createContext<ImportState | null>(null);

const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

// One import at a time. It keeps running when its sheet is closed, and its state is shown in the top bar.
export function ImportProvider({ children }: { children: ReactNode }) {
  const { reload } = useLibrary();
  const [sheetOpen, setSheetOpen] = useState(false);
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  const [results, setResults] = useState<ImportOutcome[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const job = useRef<number | null>(null);
  const runningRef = useRef(false);

  const onProgress = useCallback(
    (p: ImportProgress) => {
      // The event can arrive before the command returns its job number. Only one import runs, so the first event owns it.
      if (job.current === null) job.current = p.job;
      if (p.job !== job.current) return;
      setProgress(p);
      if (p.finished) {
        runningRef.current = false;
        setRunning(false);
        setResults(p.results);
        void reload();
      }
    },
    [reload],
  );

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    void api.onImportProgress(onProgress).then((u) => {
      unlisten = u;
    });
    return () => unlisten?.();
  }, [onProgress]);

  const start = useCallback(async (paths: string[]) => {
    if (runningRef.current || paths.length === 0) return;
    runningRef.current = true;
    job.current = null;
    setRunning(true);
    setProgress({ job: 0, done: 0, total: paths.length, current: paths[0], finished: false, results: [] });
    setResults(null);
    setError(null);
    try {
      const id = await api.importPaths(paths);
      if (job.current === null) job.current = id;
    } catch (e) {
      runningRef.current = false;
      setRunning(false);
      setProgress(null);
      setError(errorText(e, 'The files could not be added. Try again.'));
    }
  }, []);

  const cancel = useCallback(() => {
    if (job.current !== null) void api.cancelImport(job.current);
  }, []);

  const dismissResults = useCallback(() => {
    setResults(null);
    setProgress(null);
  }, []);

  // Drops: Tauri reports the file paths itself. In a browser only the file names are known, and the mock takes those.
  useEffect(() => {
    let unlisten: (() => void) | null = null;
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
    if (inTauri) {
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
          unlisten = u;
        });
    } else {
      window.addEventListener('dragenter', onDragEnter);
      window.addEventListener('dragleave', onDragLeave);
      window.addEventListener('dragover', onDragOver);
      window.addEventListener('drop', onDrop);
    }
    return () => {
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
      closeSheet: () => setSheetOpen(false),
      running,
      progress,
      results,
      error,
      start,
      cancel,
      dismissResults,
      dragging,
    }),
    [sheetOpen, running, progress, results, error, start, cancel, dismissResults, dragging],
  );

  return <ImportCtx.Provider value={value}>{children}</ImportCtx.Provider>;
}

export function useImport(): ImportState {
  const ctx = useContext(ImportCtx);
  if (!ctx) throw new Error('useImport must be used inside ImportProvider');
  return ctx;
}
