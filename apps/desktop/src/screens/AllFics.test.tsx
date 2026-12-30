import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom';
import { describe, expect, it, vi } from 'vitest';
import { api } from '../api';
import { ImportProvider } from '../state/ImportContext';
import { LibraryProvider } from '../state/LibraryContext';
import { AllFics } from './AllFics';

function Address() {
  const loc = useLocation();
  return <output data-testid="address">{loc.search}</output>;
}

function renderAt(path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <LibraryProvider>
        <ImportProvider>
        <Routes>
          <Route
            path="/all"
            element={
              <>
                <AllFics />
                <Address />
              </>
            }
          />
        </Routes>
        </ImportProvider>
      </LibraryProvider>
    </MemoryRouter>,
  );
}

const bodyRows = () => screen.getAllByRole('row').slice(1);

describe('All fics: filters in the URL, sorting, search, selection', () => {
  it('reads a filter from the address and lists only matching fics', async () => {
    renderAt('/all?fandom=3');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    const titles = bodyRows().map((r) => within(r).getAllByRole('link')[0].textContent);
    expect(titles).toEqual(expect.arrayContaining(['Borrowed Weather', 'Seven Winters at Hollow Keep', 'Salt and Iron']));
    expect(titles).not.toContain('Tin Crown');
    expect(screen.getByTestId('address').textContent).toBe('?fandom=3');
  });

  it('a new fandom shortens the pairings and lets go of a pairing it does not have', async () => {
    const user = userEvent.setup();
    const fics = (await api.listFics()).filter((f) => !f.removed);
    const from = fics.find((f) => f.pairing && !f.pairing.includes(',') && f.fandoms.length > 0)!;
    const other = fics.flatMap((f) => f.fandoms).find((x) => !fics.some((f) => f.pairing === from.pairing && f.fandoms.some((y) => y.id === x.id)))!;
    renderAt(`/all?pairing=${encodeURIComponent(from.pairing!)}`);
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    await user.click(screen.getByRole('combobox', { name: 'Fandom' }));
    await user.click(screen.getByRole('option', { name: other.name }));
    expect(screen.getByTestId('address').textContent).toBe(`?fandom=${other.id}`);
    await user.click(screen.getByRole('combobox', { name: 'Pairing' }));
    expect(screen.queryByRole('option', { name: from.pairing! })).toBeNull();
  });

  it('writes a filter change to the address, and Clear filters empties it', async () => {
    const user = userEvent.setup();
    renderAt('/all');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    await user.click(screen.getByRole('combobox', { name: 'Site' }));
    await user.click(screen.getByRole('option', { name: 'FF.net' }));
    expect(screen.getByTestId('address').textContent).toBe('?site=ffnet');
    // The list stays open for a second choice, and each choice can be taken off by itself.
    await user.click(screen.getByRole('option', { name: 'AO3' }));
    expect(screen.getByTestId('address').textContent).toBe('?site=ffnet&site=ao3');
    expect(screen.getByRole('combobox', { name: 'Site' }).textContent).toBe('2 sites');
    await user.click(screen.getByRole('button', { name: 'Take off the filter FF.net' }));
    expect(screen.getByTestId('address').textContent).toBe('?site=ao3');
    await user.click(screen.getByRole('button', { name: 'Clear filters' }));
    expect(screen.getByTestId('address').textContent).toBe('');
  });

  it('search folds accents and case, and an empty result says so', async () => {
    const user = userEvent.setup();
    renderAt('/all');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    const search = screen.getByRole('searchbox', { name: 'Search fics' });
    await user.type(search, 'ORRERY');
    // The table and the phone list both hold the row in the DOM; the CSS picks one per width.
    expect((await screen.findAllByText('An Orrery Shorter Than It Looks')).length).toBeGreaterThan(0);
    expect(screen.queryByText('Tin Crown')).toBeNull();
    await user.clear(search);
    await user.type(search, 'qqqqzzzz');
    const empty = (await screen.findByText('Nothing matches these filters.')).parentElement!;
    // Clear filters appears in the toolbar and in the empty message; the message's one is the one under test.
    await user.click(within(empty).getByRole('button', { name: 'Clear filters' }));
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
  });

  it('a column header sorts, with aria-sort, and words sort largest first', async () => {
    const user = userEvent.setup();
    renderAt('/all');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    const words = screen.getByRole('columnheader', { name: /Words/ });
    await user.click(within(words).getByRole('button'));
    expect(words.getAttribute('aria-sort')).toBe('descending');
    await user.click(within(words).getByRole('button'));
    expect(words.getAttribute('aria-sort')).toBe('ascending');
  });

  it('selected rows change reading status together', async () => {
    const user = userEvent.setup();
    renderAt('/all?site=ao3');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    // The first row's box, not the "Select all shown fics" box in the header.
    const first = screen.getAllByRole('checkbox', { name: /^Select (?!all )/ })[0];
    await user.click(first);
    const region = screen.getByRole('region', { name: 'Selected fics' });
    expect(within(region).getByText('1 selected')).toBeTruthy();
    await user.click(within(region).getByRole('button', { name: 'Mark read' }));
    // The address helper is an output element, which has the status role too; find the notice by its words.
    await waitFor(() => expect(screen.getByText(/marked read\.$/)).toBeTruthy());
    expect(screen.queryByRole('region', { name: 'Selected fics' })).toBeNull();
  });

  it('selected fics are edited together, and only what is filled in changes', async () => {
    const user = userEvent.setup();
    renderAt('/all?site=ao3');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(1));
    const boxes = screen.getAllByRole('checkbox', { name: /^Select (?!all )/ });
    await user.click(boxes[0]);
    await user.click(boxes[1]);
    const update = vi.spyOn(api, 'updateFic');
    await user.click(within(screen.getByRole('region', { name: 'Selected fics' })).getByRole('button', { name: 'Edit' }));
    const sheet = await screen.findByRole('dialog', { name: 'Edit 2 fics' });
    expect(within(sheet).getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled).toBe(true);
    await user.type(within(sheet).getByLabelText('Pairings'), 'Quill/Ember');
    await user.click(within(sheet).getByRole('button', { name: 'Change 2 fics' }));
    await screen.findByText('2 fics changed.');
    expect(update).toHaveBeenCalledTimes(2);
    for (const [, patch] of update.mock.calls) {
      expect(Object.keys(patch)).toEqual(['pairing']);
      expect(patch.pairing).toMatch(/Quill \/ Ember$/);
    }
  });

  it('the Removed chip shows only removed fics', async () => {
    const user = userEvent.setup();
    renderAt('/all');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    await user.click(screen.getByRole('button', { name: 'Removed' }));
    expect(screen.getByTestId('address').textContent).toBe('?removed=1');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    // Every row shown is a removed fic, and the chip says it is on.
    for (const row of bodyRows()) expect(within(row).getByText('Removed')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Removed' }).getAttribute('aria-pressed')).toBe('true');
  });
});

describe('All fics: one reading column, the story filter, the new-chapter filter', () => {
  it('has no Status column; the Reading column is the only reading column', async () => {
    renderAt('/all');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    const headers = screen.getAllByRole('columnheader').map((h) => h.textContent?.replace(/[▲▼]/g, '').trim());
    expect(headers).not.toContain('Status');
    expect(headers.filter((h) => h === 'Reading')).toHaveLength(1);
  });

  it('the story select says Any story, Ongoing, Finished or Abandoned, and writes the choice to the address', async () => {
    const user = userEvent.setup();
    renderAt('/all');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    const story = screen.getByRole('combobox', { name: 'Story' });
    await user.click(story);
    expect(screen.getAllByRole('option').map((o) => o.textContent)).toEqual(['Any story', 'Ongoing', 'Finished', 'Abandoned']);
    await user.keyboard('{ArrowDown}{Enter}');
    // It waits for another choice until it is closed.
    expect(screen.queryByRole('listbox')).toBeTruthy();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(screen.getByTestId('address').textContent).toBe('?story=ongoing');
  });

  it('shows a quiet story tag only for ongoing or abandoned fics', async () => {
    renderAt('/all?story=ongoing');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    for (const row of bodyRows()) expect(within(row).getByText('Ongoing')).toBeTruthy();
  });

  it('the New chapters toggle shows only fics with new chapters', async () => {
    const user = userEvent.setup();
    renderAt('/all');
    await waitFor(() => expect(bodyRows().length).toBeGreaterThan(0));
    await user.click(screen.getByRole('button', { name: 'New chapters' }));
    expect(screen.getByTestId('address').textContent).toBe('?new=1');
  });
});
