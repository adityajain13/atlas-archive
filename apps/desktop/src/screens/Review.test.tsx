import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ComponentType, ReactNode } from 'react';

// Each test gets a fresh library, so the mock's undo and counts never leak from one test into the next.
let Review: ComponentType;
let LibraryProvider: ComponentType<{ children: ReactNode }>;

beforeEach(async () => {
  vi.resetModules();
  Review = (await import('./Review')).Review;
  LibraryProvider = (await import('../state/LibraryContext')).LibraryProvider;
});

function renderReview() {
  return render(
    <MemoryRouter initialEntries={['/review']}>
      <LibraryProvider>
        <input aria-label="Some other field" />
        <Review />
      </LibraryProvider>
    </MemoryRouter>,
  );
}

const list = () => screen.getAllByRole('list', { name: /^Parts to review in/ }).flatMap((l) => within(l).getAllByRole('listitem'));
const focusedTitle = () => document.activeElement?.closest('section')?.querySelector('h2')?.firstChild?.textContent ?? '';

describe('Review keyboard and answers', () => {
  it('lists the unsure parts, with the number of guesses on the accept button', async () => {
    renderReview();
    await waitFor(() => expect(list()).toHaveLength(6));
    expect(screen.getByRole('button', { name: 'Accept all 5 guesses' })).toBeTruthy();
    // A guess is said in words as well as shown in colour.
    expect(screen.getAllByText(/Guess: cut\./).length).toBeGreaterThan(0);
    expect(screen.getByText(/No guess\. Choose one\./)).toBeTruthy();
  });

  it('C cuts the focused part, takes it off the list, and moves focus to the next one', async () => {
    renderReview();
    await waitFor(() => expect(list()).toHaveLength(6));
    fireEvent.keyDown(document.body, { key: 'c' });
    await waitFor(() => expect(list()).toHaveLength(5));
    expect(focusedTitle()).toBe('Second Bell, Third Year');
  });

  it('arrow keys move focus down and up through the list', async () => {
    renderReview();
    await waitFor(() => expect(list()).toHaveLength(6));
    fireEvent.keyDown(document.body, { key: 'ArrowDown' });
    expect(focusedTitle()).toBe('Second Bell, Third Year');
    fireEvent.keyDown(document.body, { key: 'ArrowUp' });
    expect(focusedTitle()).toBe('The Salt Ledger Between Two Tides');
  });

  it('Z undoes the last answer and puts the part back where it was', async () => {
    renderReview();
    await waitFor(() => expect(list()).toHaveLength(6));
    fireEvent.keyDown(document.body, { key: 'c' });
    await waitFor(() => expect(list()).toHaveLength(5));
    fireEvent.keyDown(document.body, { key: 'z' });
    await waitFor(() => expect(list()).toHaveLength(6));
    expect(focusedTitle()).toBe('The Salt Ledger Between Two Tides');
    expect(screen.queryByText(/^Cut “/)).toBeNull();
  });

  it('keys never fire while the person is typing', async () => {
    renderReview();
    await waitFor(() => expect(list()).toHaveLength(6));
    const field = screen.getByLabelText('Some other field');
    field.focus();
    fireEvent.keyDown(field, { key: 'c' });
    fireEvent.keyDown(field, { key: 'k' });
    fireEvent.keyDown(field, { key: 'z' });
    expect(list()).toHaveLength(6);
  });

  it('K keeps the focused part, and the line under the list says so', async () => {
    renderReview();
    await waitFor(() => expect(list()).toHaveLength(6));
    fireEvent.keyDown(document.body, { key: 'K' });
    await waitFor(() => expect(list()).toHaveLength(5));
    expect(screen.getByRole('status').textContent).toContain('Kept');
  });

  it('Accept all asks first and says how many will be cut and kept, then clears the guesses', async () => {
    const user = userEvent.setup();
    renderReview();
    await waitFor(() => expect(list()).toHaveLength(6));
    await user.click(screen.getByRole('button', { name: 'Accept all 5 guesses' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Accept 5 guesses?' });
    expect(dialog.textContent).toContain('This cuts 3 parts and keeps 2 parts.');
    await user.click(within(dialog).getByRole('button', { name: 'Accept all 5' }));
    await waitFor(() => expect(list()).toHaveLength(1));
    expect(screen.getByText(/No guess\. Choose one\./)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Accept all/ })).toBeNull();
  });
});

describe('Review by story', () => {
  afterEach(() => vi.restoreAllMocks());

  it('puts the parts of one story under its title, and accepts the guesses of that story alone', async () => {
    const { api } = await import('../api');
    const real = await api.listReview();
    const part = (id: string, fic: number, title: string) => ({ ...real[0], id, fic_id: fic, fic_title: title, guess: 'cut' as const });
    // The parts of the first story are not next to each other.
    vi.spyOn(api, 'listReview').mockResolvedValue([part('1', 71, 'First Quay'), part('2', 72, 'Second Quay'), part('3', 71, 'First Quay')]);
    const accept = vi.spyOn(api, 'acceptGuesses').mockResolvedValue(undefined as never);
    const user = userEvent.setup();
    renderReview();
    const first = await screen.findByRole('list', { name: 'Parts to review in First Quay' });
    expect(within(first).getAllByRole('listitem')).toHaveLength(2);
    await user.click(screen.getByRole('button', { name: 'Accept these 2 guesses' }));
    await user.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Accept all 2' }));
    await waitFor(() => expect(accept).toHaveBeenCalledWith([{ fic_id: 71, id: '1' }, { fic_id: 71, id: '3' }]));
  });

  it('puts accepted guesses back when they cannot be saved', async () => {
    const { api } = await import('../api');
    vi.spyOn(api, 'acceptGuesses').mockRejectedValue('The disk is full.');
    const user = userEvent.setup();
    renderReview();
    await user.click(await screen.findByRole('button', { name: /^Accept all/ }));
    const before = screen.getAllByRole('listitem').length;
    await user.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: /^Accept all/ }));
    await screen.findByText('The disk is full.');
    expect(screen.getAllByRole('listitem')).toHaveLength(before);
    expect(screen.queryByText(/^Accepted/)).toBeNull();
  });
});
