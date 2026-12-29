import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ComponentType, ReactNode } from 'react';

// Each test gets a fresh library, so the mock's typo answers never leak from one test into the next.
let Review: ComponentType;
let LibraryProvider: ComponentType<{ children: ReactNode }>;
let api: typeof import('../api').api;

beforeEach(async () => {
  vi.resetModules();
  Review = (await import('./Review')).Review;
  LibraryProvider = (await import('../state/LibraryContext')).LibraryProvider;
  api = (await import('../api')).api;
});

function renderTypos(path = '/review?tab=typos') {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <LibraryProvider>
        <Review />
      </LibraryProvider>
    </MemoryRouter>,
  );
}

const tab = (name: string) => screen.getByRole('tab', { name: new RegExp(name) });

describe('Review: Typos tab', () => {
  it('opens on the Typos tab from the address, with the unsure count as its badge', async () => {
    renderTypos();
    await screen.findByText('Change to “gray”?');
    expect(tab('Typos').getAttribute('aria-selected')).toBe('true');
    expect(tab('Notes').getAttribute('aria-selected')).toBe('false');
    expect(tab('Typos').textContent).toContain('2');
  });

  it('lists the not sure rows first, with their line and the change asked for', async () => {
    renderTypos();
    await screen.findByText('Change to “gray”?');
    expect(screen.getByText('Change to “lantern to”?')).toBeTruthy();
    // The old word is scratched out in the line it sits in.
    const mark = screen.getAllByText('grey').find((el) => el.tagName === 'DEL');
    expect(mark).toBeTruthy();
  });

  it('fixed by itself rows are closed by default and open from their summary', async () => {
    renderTypos();
    await screen.findByText('Change to “gray”?');
    const summaries = screen.getAllByText(/Fixed by itself/);
    expect(summaries.length).toBe(3);
    expect(summaries[0].closest('details')?.open).toBe(false);
  });

  it('Edit puts a line in the person\'s own words, and Undo takes both back', async () => {
    const user = userEvent.setup();
    const saved = vi.spyOn(api, 'fixEdit');
    renderTypos();
    const row = (await screen.findByText('Change to “gray”?')).closest('li')!;
    await user.click(within(row).getByRole('button', { name: 'Edit' }));
    const box = within(row).getByRole<HTMLTextAreaElement>('textbox', { name: 'The line in your words' });
    expect(box.value).toContain('gray');
    fireEvent.change(box, { target: { value: box.value.replace('gray', 'pale') } });
    await user.click(within(row).getByRole('button', { name: 'Save' }));
    await screen.findByText('Changed to your words.');
    await waitFor(() => expect(saved).toHaveBeenCalled());
    expect(saved.mock.calls[0][2]).toContain('grey');
    expect(saved.mock.calls[0][3]).toContain('pale');
    await waitFor(() => expect(screen.queryByText('Change to “gray”?')).toBeNull());
    const removed = vi.spyOn(api, 'editRemove');
    await user.click(within(screen.getByRole('status')).getByRole('button', { name: 'Undo' }));
    await screen.findByText('Change to “gray”?');
    expect(removed).toHaveBeenCalledTimes(1);
  });

  it('Change takes the row off the list, and Undo brings it back', async () => {
    const user = userEvent.setup();
    renderTypos();
    await screen.findByText('Change to “gray”?');
    await user.click(screen.getAllByRole('button', { name: 'Change' })[0]);
    await waitFor(() => expect(screen.queryByText('Change to “gray”?')).toBeNull());
    const status = screen.getByRole('status');
    expect(status.textContent).toContain('Changed.');
    await user.click(within(status).getByRole('button', { name: 'Undo' }));
    await screen.findByText('Change to “gray”?');
  });

  it('These are fine answers every fixed by itself row of that fic at once', async () => {
    const user = userEvent.setup();
    renderTypos();
    await screen.findByText('Change to “gray”?');
    expect(screen.getAllByText(/Fixed by itself/).length).toBe(3);
    await user.click(screen.getAllByRole('button', { name: 'These are fine' })[0]);
    await waitFor(() => expect(screen.getAllByText(/Fixed by itself/).length).toBe(2));
    // The unsure row of the same fic is still there.
    expect(screen.getByText('Change to “gray”?')).toBeTruthy();
  });

  it('a refused answer puts the row back with the message', async () => {
    const user = userEvent.setup();
    renderTypos();
    await screen.findByText('Change to “gray”?');
    vi.spyOn(api, 'fixesAnswer').mockRejectedValueOnce(new Error('The library is busy. Try again.'));
    await user.click(screen.getAllByRole('button', { name: 'Change' })[0]);
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('The library is busy. Try again.');
    expect(screen.getByText('Change to “gray”?')).toBeTruthy();
  });

  it('a fic link narrows the list to that fic and leads back to it', async () => {
    renderTypos('/review?tab=typos&fic=2');
    await screen.findByText('Change to “lantern to”?');
    expect(screen.queryByText('Change to “gray”?')).toBeNull();
    // The review of one fic leads back to that fic, and not to the whole list.
    expect(screen.getByRole('button', { name: 'Back to the fic' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Export answers' })).toBeNull();
  });

  it('the Notes tab is the default when the address has no tab', async () => {
    renderTypos('/review');
    await screen.findAllByRole('list', { name: /^Parts to review in/ });
    expect(tab('Notes').getAttribute('aria-selected')).toBe('true');
  });
});

describe('Canadian spelling', () => {
  it('is one line per fic, which can be undone, kept or turned off for all', async () => {
    const user = userEvent.setup();
    window.location.hash = '#/review?tab=typos';
    renderTypos();
    const words = () => screen.queryAllByText(/to Canadian spelling$/).length;
    await waitFor(() => expect(words()).toBe(3));
    const row = screen.getByText('214 words to Canadian spelling').closest('li') as HTMLElement;
    await user.click(within(row).getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(words()).toBe(2));
    await user.click(screen.getByRole('button', { name: 'Keep the spelling in all of them' }));
    await waitFor(() => expect(words()).toBe(0));
    await user.click(screen.getByRole('switch', { name: 'Canadian spelling' }));
    await waitFor(async () => expect(await api.spelling()).toBe(false));
  });
});
