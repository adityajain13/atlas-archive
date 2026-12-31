import { useRef, useState, type RefObject } from 'react';
import { api } from '../../api';
import { wordsIn } from '../../components/reader/SelectionMenu';
import type { Selected, SurfaceHandle } from '../../components/reader/Surface';
import { errorText } from '../errors';
import { plural } from '../format';
import { strikeText } from './highlight';
import type { ShowNotice } from './useNotice';

const UNDO_MS = 8000;

// What the menu over selected text does.
export function useSelectedText(id: number, surface: RefObject<SurfaceHandle>, showNotice: ShowNotice) {
  // The selected text whose menu is open.
  const [picked, setPicked] = useState<Selected | null>(null);

  // Selected text goes from the story for good, and can be brought back here or from Review.
  const deleting = useRef(false);
  const deletePicked = async (p: Selected) => {
    setPicked(null);
    if (deleting.current) return;
    deleting.current = true;
    const unstrike = strikeText(p.range);
    window.getSelection()?.removeAllRanges();
    try {
      const key = await api.editCut(id, p.span);
      await surface.current?.reload();
      const bringBack = () =>
        void api.editRemove(id, key).then(
          () => surface.current?.reload(),
          (e: unknown) => showNotice(errorText(e, 'The text could not be brought back. Try from Review.')),
        );
      showNotice(`Deleted ${plural(wordsIn(p.text), 'word', 'words')}.`, bringBack, UNDO_MS);
    } catch (e) {
      showNotice(errorText(e, 'That text could not be deleted. Try again.'));
    } finally {
      unstrike();
      deleting.current = false;
    }
  };
  const copyPicked = (p: Selected) => {
    setPicked(null);
    navigator.clipboard?.writeText(p.text).then(
      () => showNotice('Copied.'),
      () => showNotice('The text could not be copied.'),
    );
  };

  return { picked, setPicked, deletePicked, copyPicked };
}
