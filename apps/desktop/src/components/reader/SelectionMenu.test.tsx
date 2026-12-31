import { fireEvent, render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { SelectionMenu } from './SelectionMenu';

const picked = { span: { chapter: 0, block: 0, char: 0, end_block: 0, end_char: 9 }, text: 'See you\nsoon', range: document.createRange(), x: 40, y: 40 };

it('offers to delete the selected words, and a press elsewhere or Escape shuts it', () => {
  const [onDelete, onCopy, onClose, page] = [vi.fn(), vi.fn(), vi.fn(), vi.fn()];
  window.addEventListener('keydown', page);
  render(<SelectionMenu picked={picked} onDelete={onDelete} onCopy={onCopy} onClose={onClose} />);
  const del = screen.getByRole('menuitem', { name: 'Delete 3 words' });
  expect(document.activeElement).toBe(del);
  fireEvent.keyDown(del, { key: 'ArrowDown' });
  expect(document.activeElement).toBe(screen.getByRole('menuitem', { name: 'Copy' }));
  fireEvent.keyDown(document.activeElement as Element, { key: 'Escape' });
  fireEvent.pointerDown(document.body);
  expect(onClose).toHaveBeenCalledTimes(2);
  expect(page, 'the reader does not hear the keys').not.toHaveBeenCalled();
  fireEvent.click(del);
  expect(onDelete).toHaveBeenCalledTimes(1);
  window.removeEventListener('keydown', page);
});
