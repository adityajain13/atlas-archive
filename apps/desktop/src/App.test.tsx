import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { App } from './App';

describe('Add fics flow, end to end on the mock', () => {
  beforeEach(() => {
    window.location.hash = '#/library';
  });

  it('shows progress while files are added, then every kind of result', async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole('heading', { name: 'Library' });
    await user.click(screen.getAllByRole('button', { name: 'Add fics' })[0]);
    const dialog = await screen.findByRole('dialog', { name: 'Add fics' });
    await user.click(within(dialog).getByRole('button', { name: 'Choose files' }));

    // Progress: "n of total", the current name, and a Cancel that is there while it runs.
    expect(await within(dialog).findByText(/of 12$/)).toBeTruthy();
    expect(within(dialog).getByRole('progressbar', { name: 'Adding fics' })).toBeTruthy();
    expect(within(dialog).getByRole('button', { name: 'Cancel' })).toBeTruthy();

    // Results: each kind appears, with its own words.
    await within(dialog).findByRole('button', { name: 'Done' }, { timeout: 8000 });
    expect(within(dialog).getByRole('heading', { name: 'Added' })).toBeTruthy();
    expect(within(dialog).getByRole('heading', { name: 'Already here' })).toBeTruthy();
    expect(within(dialog).getByRole('heading', { name: 'Other copies of fics you have' })).toBeTruthy();
    expect(within(dialog).getByRole('heading', { name: 'PDFs' })).toBeTruthy();
    expect(within(dialog).getByText(/fresh copy of each one/)).toBeTruthy();
    expect(within(dialog).getByRole('heading', { name: 'Not added' })).toBeTruthy();
    expect(within(dialog).getByRole('link', { name: /Review \d+ parts?/ })).toBeTruthy();
  }, 15000);

  it('a newer copy can be used or kept, and the choice is shown', async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole('heading', { name: 'Library' });
    await user.click(screen.getAllByRole('button', { name: 'Add fics' })[0]);
    const dialog = await screen.findByRole('dialog', { name: 'Add fics' });
    await user.click(within(dialog).getByRole('button', { name: 'Choose files' }));
    await within(dialog).findByRole('button', { name: 'Done' }, { timeout: 8000 });
    await user.click(within(dialog).getAllByRole('button', { name: 'Use the new copy' })[0]);
    expect(await within(dialog).findByText('Using the new copy.')).toBeTruthy();
  }, 15000);

  it('closing the sheet leaves the results for the top bar', async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole('heading', { name: 'Library' });
    await user.click(screen.getAllByRole('button', { name: 'Add fics' })[0]);
    const dialog = await screen.findByRole('dialog', { name: 'Add fics' });
    await user.click(within(dialog).getByRole('button', { name: 'Choose files' }));
    await within(dialog).findByRole('button', { name: 'Done' }, { timeout: 8000 });
    await user.click(within(dialog).getByRole('button', { name: 'Close' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(screen.getByRole('button', { name: 'Adding finished. See results' })).toBeTruthy();
  }, 15000);
});
