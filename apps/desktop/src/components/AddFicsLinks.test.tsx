import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { App } from '../App';

// The links path on the browser mock: the sheet, its rows, and the fake site's answers. The mock runs at a quick pace.
async function openSheet(user: ReturnType<typeof userEvent.setup>) {
  render(<App />);
  await screen.findByRole('heading', { name: 'Library' });
  await user.click(screen.getAllByRole('button', { name: 'Add fics' })[0]);
  return screen.findByRole('dialog', { name: 'Add fics' });
}

describe('Add fics: paste links, on the mock', () => {
  beforeEach(() => {
    window.location.hash = '#/library';
  });

  it('the first screen is the paste box, with files under a divider', async () => {
    const user = userEvent.setup();
    const dialog = await openSheet(user);

    expect(within(dialog).getByLabelText('Paste links')).toBeTruthy();
    expect(within(dialog).getByText('AO3 or FF.net, one or many.')).toBeTruthy();
    expect((within(dialog).getByRole('button', { name: 'Get fics' }) as HTMLButtonElement).disabled).toBe(true);
    expect(within(dialog).getByText('Or add files you have')).toBeTruthy();
    expect(within(dialog).getByRole('button', { name: 'Choose files' })).toBeTruthy();
    expect(within(dialog).getByRole('button', { name: 'Choose a folder' })).toBeTruthy();
  });

  it('text with no fic link says how to get one', async () => {
    const user = userEvent.setup();
    const dialog = await openSheet(user);
    await user.type(within(dialog).getByLabelText('Paste links'), 'hello there');
    await user.click(within(dialog).getByRole('button', { name: 'Get fics' }));
    expect(await within(dialog).findByRole('alert')).toBeTruthy();
    expect(within(dialog).getByText('No AO3 or FF.net fic link found. Open the fic and copy its address.')).toBeTruthy();
  });

  it('a fic already in the library says so, with a way to check for a newer copy; skipped lines are counted', async () => {
    const user = userEvent.setup();
    const dialog = await openSheet(user);
    await user.type(
      within(dialog).getByLabelText('Paste links'),
      'a note first{enter}https://archiveofourown.org/works/103{enter}https://archiveofourown.org/series/9',
    );
    await user.click(within(dialog).getByRole('button', { name: 'Get fics' }));

    const row = await within(dialog).findByTestId('fetch-row-ao3-103');
    expect(within(row).getByText('Already in your library.')).toBeTruthy();
    expect(within(row).getByRole('button', { name: 'Check for a newer copy' })).toBeTruthy();
    expect(within(dialog).getByText('Skipped 2 lines with no fic link.')).toBeTruthy();
  });

  it('a fetched fic goes through the import and shows Added in its own row, with no second results sheet', async () => {
    const user = userEvent.setup();
    const dialog = await openSheet(user);
    await user.type(within(dialog).getByLabelText('Paste links'), 'https://www.fanfiction.net/s/201/1/');
    await user.click(within(dialog).getByRole('button', { name: 'Get fics' }));

    const row = await within(dialog).findByTestId('fetch-row-ffnet-201');
    expect(await within(row).findByText(/Chapter \d+ of 3/)).toBeTruthy();
    expect(await within(row).findByText(/^Added\./, undefined, { timeout: 10000 })).toBeTruthy();
    expect(within(dialog).queryByRole('button', { name: 'Done' })).toBeNull();
    expect(within(dialog).queryByRole('heading', { name: 'Added' })).toBeNull();
  }, 20000);

  it('checking for a newer copy of a fic already here offers the choice in its row', async () => {
    const user = userEvent.setup();
    const dialog = await openSheet(user);
    await user.type(within(dialog).getByLabelText('Paste links'), 'https://archiveofourown.org/works/103');
    await user.click(within(dialog).getByRole('button', { name: 'Get fics' }));
    const row = await within(dialog).findByTestId('fetch-row-ao3-103');
    await user.click(within(row).getByRole('button', { name: 'Check for a newer copy' }));

    expect(await within(row).findByRole('button', { name: 'Use the new copy' }, { timeout: 10000 })).toBeTruthy();
    expect(within(row).getByRole('button', { name: 'Keep mine' })).toBeTruthy();
    await user.click(within(row).getByRole('button', { name: 'Keep mine' }));
    expect(await within(row).findByText('Keeping your copy.')).toBeTruthy();
    expect(within(dialog).queryByRole('button', { name: 'Done' })).toBeNull();
  }, 15000);

  it('a human check shows Needs you in the row and the header, and clears when the fic loads', async () => {
    const user = userEvent.setup();
    const dialog = await openSheet(user);
    await user.type(within(dialog).getByLabelText('Paste links'), 'https://archiveofourown.org/works/102');
    await user.click(within(dialog).getByRole('button', { name: 'Get fics' }));
    await user.click(within(dialog).getByRole('button', { name: 'Close' }));

    const header = await screen.findByRole('button', { name: 'Needs you' }, { timeout: 8000 });
    expect(header).toBeTruthy();
    await user.click(header);
    const reopened = await screen.findByRole('dialog', { name: 'Add fics' });
    const row = within(reopened).getByTestId('fetch-row-ao3-102');
    expect(within(row).getByRole('button', { name: 'Open the page' })).toBeTruthy();
    await waitFor(() => expect(within(row).getByText(/^Added\./)).toBeTruthy(), { timeout: 12000 });
  }, 25000);

  it('a fic that fails says it was not added, with Try again', async () => {
    const user = userEvent.setup();
    const dialog = await openSheet(user);
    await user.type(within(dialog).getByLabelText('Paste links'), 'https://archiveofourown.org/works/104');
    await user.click(within(dialog).getByRole('button', { name: 'Get fics' }));
    const row = await within(dialog).findByTestId('fetch-row-ao3-104');
    expect(await within(row).findByText('Not added. This fic came back with no story text. Try again later.', undefined, { timeout: 8000 })).toBeTruthy();
    expect(within(row).getByRole('button', { name: 'Try again' })).toBeTruthy();
  }, 15000);
});
