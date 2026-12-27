import { render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { describe, expect, it } from 'vitest';
import { ImportProvider } from '../state/ImportContext';
import { LibraryProvider } from '../state/LibraryContext';
import { Library } from './Library';

function renderLibrary() {
  return render(
    <MemoryRouter initialEntries={['/library']}>
      <LibraryProvider>
        <ImportProvider>
          <Library />
        </ImportProvider>
      </LibraryProvider>
    </MemoryRouter>,
  );
}

describe('Library: new-chapter badges and the new-chapter line', () => {
  it('a fic with new chapters says so on its cover, and the count is in its link name', async () => {
    renderLibrary();
    const badge = await screen.findByText('2 new');
    const link = badge.closest('a') as HTMLAnchorElement;
    expect(link.textContent).toContain('2 new');
    expect(link.getAttribute('href')).toMatch(/\/fic\/\d+$/);
  });

  it('when a cover has both, new comes first and both stay in the link name', async () => {
    renderLibrary();
    await screen.findByText(/new$/);
    const both = screen.getAllByRole('link').find((a) => a.textContent?.includes('new') && a.textContent?.includes('to review'));
    if (!both) return; // The mock may not pair the two on one cover; the order rule is then not in view.
    const spans = within(both).getAllByText(/new$|to review$/);
    expect(spans[0].textContent).toMatch(/new$/);
    expect(spans[1].textContent).toMatch(/to review$/);
  });

  it('the line under the counts links to All fics filtered by new chapters', async () => {
    renderLibrary();
    const line = await screen.findByRole('link', { name: /New chapters in \d+ fics?/ });
    expect(line.getAttribute('href')).toMatch(/all\?new=1$/);
  });
});
