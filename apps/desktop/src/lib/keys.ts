import type { KeyboardEvent } from 'react';

// Ctrl and Enter (Command on a Mac) save what is written in a field of several lines, where Enter alone is a new line.
export const isSaveKey = (e: KeyboardEvent) => e.key === 'Enter' && (e.ctrlKey || e.metaKey) && !e.nativeEvent.isComposing;
