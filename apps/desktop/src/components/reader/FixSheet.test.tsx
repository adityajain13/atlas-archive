import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../api';
import { FixSheet } from './FixSheet';

// The backend's answer for a held word is stubbed, so the sheet is tested on its own: the sentence, the word's place
// in the field's own units, and what it does with the answer.
const SPOT = { chapter: 1, block: 1, char: 0 };
const SENTENCE = '🕯 Mara lit the lanternto before the rain came back.';
const FIXED = '🕯 Mara lit the lantern to before the rain came back.';

function stubReader() {
  // The word starts after the emoji and "Mara lit the ": 15 code points, which the field counts as 16 units.
  vi.spyOn(api, 'editSentenceAt').mockResolvedValue({ sentence: SENTENCE, word: 'lanternto', word_start: 15 });
}

function renderSheet(overrides: Partial<{ onChanged: () => void; onDone: (m: string) => void; onClose: () => void }> = {}) {
  const props = {
    onChanged: vi.fn(),
    onDone: vi.fn(),
    onClose: vi.fn(),
    ...overrides,
  };
  render(<FixSheet ficId={1} spot={SPOT} wide={false} {...props} />);
  return props;
}

const field = () => screen.getByLabelText('The line') as HTMLTextAreaElement;

afterEach(() => {
  vi.restoreAllMocks();
});

describe('Fix this line', () => {
  it('opens with the sentence in the field and the held word selected, counted in the field\'s own units', async () => {
    stubReader();
    renderSheet();
    // The selection is set by an effect after the text arrives, so it is waited for too.
    await waitFor(() => expect(field().selectionStart).toBe(16));
    expect(field().value).toBe(SENTENCE);
    expect(field().selectionEnd).toBe(16 + 'lanternto'.length);
  });

  it('lifting the finger that held the word keeps the cursor in the field', async () => {
    stubReader();
    renderSheet();
    await waitFor(() => expect(field().selectionStart).toBe(16));
    field().blur();
    expect(fireEvent.touchEnd(document.body), 'the lift is not a click on the story').toBe(false);
    expect(document.activeElement).toBe(field());
    expect(field().selectionEnd).toBe(16 + 'lanternto'.length);
    // Only that one lift.
    expect(fireEvent.touchEnd(document.body)).toBe(true);
  });

  it('Save is off until the text has changed', async () => {
    stubReader();
    renderSheet();
    await waitFor(() => expect(field().value).toBe(SENTENCE));
    const save = screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    fireEvent.change(field(), { target: { value: FIXED } });
    expect(save.disabled).toBe(false);
    fireEvent.change(field(), { target: { value: SENTENCE } });
    expect(save.disabled).toBe(true);
  });

  it('Ctrl and Enter save, and keys still held do not answer the question that follows', async () => {
    stubReader();
    const save = vi.spyOn(api, 'editSave').mockResolvedValue({ changed: true, offer: { old: 'lanternto', new: 'lantern to', places: 3 } });
    renderSheet();
    await waitFor(() => expect(field().value).toBe(SENTENCE));
    fireEvent.keyDown(field(), { key: 'Enter', ctrlKey: true });
    expect(save, 'nothing was changed yet').not.toHaveBeenCalled();
    fireEvent.change(field(), { target: { value: FIXED } });
    fireEvent.keyDown(field(), { key: 'Enter' });
    expect(save, 'Enter alone is a new line').not.toHaveBeenCalled();
    fireEvent.keyDown(field(), { key: 'Enter', ctrlKey: true });
    expect(save).toHaveBeenCalledTimes(1);
    const one = await screen.findByRole('button', { name: 'Only this one' });
    expect(document.activeElement, 'a second press changes nothing more').toBe(one);
    expect(fireEvent.keyDown(one, { key: 'Enter', ctrlKey: true, repeat: true })).toBe(false);
    expect(fireEvent.keyDown(one, { key: 'Enter' })).toBe(true);
  });

  it('a save with no other places to change closes with "Saved."', async () => {
    const user = userEvent.setup();
    stubReader();
    const save = vi.spyOn(api, 'editSave').mockResolvedValue({ changed: true, offer: null });
    const props = renderSheet();
    await waitFor(() => expect(field().value).toBe(SENTENCE));
    const removed = '🕯 Mara lit the lanternto before the rain back.';
    fireEvent.change(field(), { target: { value: removed } });
    await user.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(props.onDone).toHaveBeenCalledWith('Saved.'));
    expect(save).toHaveBeenCalledWith(1, SPOT, SENTENCE, removed);
    expect(props.onChanged).toHaveBeenCalled();
  });

  it('a save that the backend says changed nothing stays open and says so', async () => {
    const user = userEvent.setup();
    stubReader();
    vi.spyOn(api, 'editSave').mockResolvedValue({ changed: false, offer: null });
    const props = renderSheet();
    await waitFor(() => expect(field().value).toBe(SENTENCE));
    fireEvent.change(field(), { target: { value: FIXED } });
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByText('Nothing was changed.')).toBeTruthy();
    expect(props.onDone).not.toHaveBeenCalled();
  });

  it('a backend error is shown as it is', async () => {
    const user = userEvent.setup();
    stubReader();
    vi.spyOn(api, 'editSave').mockRejectedValue(new Error('The book file is read only.'));
    renderSheet();
    await waitFor(() => expect(field().value).toBe(SENTENCE));
    fireEvent.change(field(), { target: { value: FIXED } });
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect((await screen.findByRole('alert')).textContent).toContain('The book file is read only.');
  });

  it('a word split offers to change the same word in other places, and "Change them all" changes them', async () => {
    const user = userEvent.setup();
    stubReader();
    vi.spyOn(api, 'editSave').mockResolvedValue({ changed: true, offer: { old: 'lanternto', new: 'lantern to', places: 3 } });
    const everywhere = vi.spyOn(api, 'editEverywhere').mockResolvedValue(3);
    const props = renderSheet();
    await waitFor(() => expect(field().value).toBe(SENTENCE));
    fireEvent.change(field(), { target: { value: FIXED } });
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByText('Change “lanternto” to “lantern to” in 3 more places?')).toBeTruthy();
    expect(props.onDone).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Change them all' }));
    await waitFor(() => expect(props.onDone).toHaveBeenCalledWith('Saved.'));
    expect(everywhere).toHaveBeenCalledWith(1, 'lanternto', 'lantern to');
  });

  it('"Only this one" leaves the other places as they are', async () => {
    const user = userEvent.setup();
    stubReader();
    vi.spyOn(api, 'editSave').mockResolvedValue({ changed: true, offer: { old: 'lanternto', new: 'lantern to', places: 3 } });
    const everywhere = vi.spyOn(api, 'editEverywhere');
    const props = renderSheet();
    await waitFor(() => expect(field().value).toBe(SENTENCE));
    fireEvent.change(field(), { target: { value: FIXED } });
    await user.click(screen.getByRole('button', { name: 'Save' }));
    await user.click(await screen.findByRole('button', { name: 'Only this one' }));
    expect(props.onDone).toHaveBeenCalledWith('Saved.');
    expect(everywhere).not.toHaveBeenCalled();
  });
});
