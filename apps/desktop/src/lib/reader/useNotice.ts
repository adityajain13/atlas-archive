import { useCallback, useEffect, useRef, useState } from 'react';

const NOTICE_MS = 4000;

export interface ReaderNotice {
  text: string;
  undo?: () => void;
}
export type ShowNotice = (text: string, undo?: () => void, ms?: number) => void;

// The one line over the text that says what was done, for a few seconds, with an Undo when there is one.
export function useNotice() {
  const [notice, setNotice] = useState<ReaderNotice | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>();
  useEffect(() => () => clearTimeout(timer.current), []);
  const showNotice = useCallback<ShowNotice>((text, undo, ms = NOTICE_MS) => {
    clearTimeout(timer.current);
    setNotice({ text, undo });
    timer.current = setTimeout(() => setNotice(null), ms);
  }, []);
  const clearNotice = useCallback(() => setNotice(null), []);
  return { notice, showNotice, clearNotice };
}
