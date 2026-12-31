import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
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
    expect(within(dialog).getByText('AO3 or FF.net, one or many. An AO3 series link works too.')).toBeTruthy();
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
    expect(within(dialog).getByText('Skipped 1 line with no fic link.')).toBeTruthy();
    expect(within(dialog).getByRole('link', { name: 'Choose from the series' }).getAttribute('href')).toMatch(/mine\/series-9$/);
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

  it('a fic that is gone can be looked for on the other site, and the link found there takes its place', async () => {
    const user = userEvent.setup();
    const { api } = await import('../api');
    const opened = vi.spyOn(api, 'openUrl').mockResolvedValue();
    const dialog = await openSheet(user);
    await user.type(within(dialog).getByLabelText('Paste links'), 'https://www.fanfiction.net/s/202/1/Ledger-Moths');
    await user.click(within(dialog).getByRole('button', { name: 'Get fics' }));
    const row = await within(dialog).findByTestId('fetch-row-ffnet-202');
    await user.click(await within(row).findByRole('button', { name: 'Look on AO3' }, { timeout: 8000 }));
    expect(opened.mock.calls[0][0]).toContain('archiveofourown.org/works/search');
    await user.type(within(row).getByLabelText('Found it? Paste its link'), 'https://archiveofourown.org/works/103');
    await user.click(within(row).getByRole('button', { name: 'Get it' }));
    expect(await within(dialog).findByTestId('fetch-row-ao3-103')).toBeTruthy();
    await waitFor(() => expect(within(dialog).queryByTestId('fetch-row-ffnet-202')).toBeNull());
  }, 20000);
});

describe('Add fics: PDFs with no link, on the mock', () => {
  const openWithPdfs = async (user: ReturnType<typeof userEvent.setup>, titles: string[]) => {
    window.location.hash = '#/library';
    const dialog = await openSheet(user);
    const { api } = await import('../api');
    const real = await api.wantedList();
    const list = titles.map((title, i) => ({ key: `pdf-t${i}`, url: null, site: null, title, from: 'pdf' as const, state: 'no_link' as const, reason: null, has_pdf: true }));
    const listed = vi.spyOn(api, 'wantedList').mockImplementation(async () => [...real, ...list]);
    const used = vi.spyOn(api, 'wantedUsePdf').mockImplementation(async (key) => {
      const at = list.findIndex((w) => w.key === key);
      if (list[at].title === 'Broken Scan') throw new Error('This PDF has no text to read. It may be a scan.');
      list.splice(at, 1);
      return 1;
    });
    // Closing the sheet and opening it again: the PDFs are still there.
    await user.click(within(dialog).getByRole('button', { name: 'Close' }));
    await user.click(screen.getAllByRole('button', { name: 'Add fics' })[0]);
    return { sheet: await screen.findByRole('dialog', { name: 'Add fics' }), listed, used };
  };

  afterEach(() => vi.restoreAllMocks());

  it('they stay in the sheet, and a link to another site offers the PDF', async () => {
    const user = userEvent.setup();
    const { sheet, used } = await openWithPdfs(user, ['Invented Harbour']);
    const row = await within(sheet).findByTestId('pdf-t0');
    expect(within(sheet).queryByRole('button', { name: /Use all/ })).toBeNull();
    await user.click(within(row).getByRole('button', { name: 'Paste its link' }));
    await user.type(within(row).getByRole('textbox'), 'https://writer.example.net/Harbour/index/');
    await user.click(within(row).getByRole('button', { name: 'Save link' }));
    expect(await within(row).findByText('The app only gets fics from AO3 and FF.net, not from writer.example.net. Use the PDF instead.')).toBeTruthy();
    await user.click(within(row).getByRole('button', { name: 'Use the PDF' }));
    await waitFor(() => expect(used).toHaveBeenCalledWith('pdf-t0'));
  });

  it('one button uses them all, and one that cannot be read says why and does not stop the rest', async () => {
    const user = userEvent.setup();
    const { sheet, used } = await openWithPdfs(user, ['Broken Scan', 'Invented Harbour', 'Invented Quay']);
    await user.click(await within(sheet).findByRole('button', { name: 'Use all 3 PDFs' }));
    expect(await within(sheet).findByText('2 fics added from your PDFs.')).toBeTruthy();
    expect(used).toHaveBeenCalledTimes(3);
    expect(within(sheet).getByText('This PDF has no text to read. It may be a scan.')).toBeTruthy();
  });
});
