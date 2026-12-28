import type { FicStatus, PassageItem, ReadingStatus, Site } from '../api/types';

export const FIC_STATUS_LABEL: Record<FicStatus, string> = {
  finished: 'Finished',
  ongoing: 'Ongoing',
  abandoned: 'Abandoned',
  unknown: 'Not known',
};

export const READING_LABEL: Record<ReadingStatus, string> = {
  to_read: 'To read',
  reading: 'Reading',
  read: 'Read',
};

export const SITE_LABEL: Record<Site, string> = {
  ao3: 'AO3',
  ffnet: 'FF.net',
  other: 'Other',
};

export const POSITION_LABEL: Record<PassageItem['position'], string> = {
  start: 'first paragraph',
  end: 'last paragraph',
  'whole chapter': 'whole chapter',
  other: 'middle of chapter',
};

// True while the person is typing, so a shortcut key is never taken as a command.
export function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target instanceof HTMLInputElement && target.type === 'checkbox') return false;
  return target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName);
}
