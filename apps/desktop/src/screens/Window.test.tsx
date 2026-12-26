import { render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import { ImportProvider } from '../state/ImportContext';
import { LibraryProvider } from '../state/LibraryContext';
import { AllFics } from './AllFics';

// A large library: the table draws only the rows near the screen, but keeps the full row count for assistive tech.
beforeAll(() => {
  vi.stubEnv('VITE_MOCK_FICS', '2000');
});

describe('All fics with 2,000 fics', () => {
  it('draws a window of rows and says how many there are', async () => {
    render(
      <MemoryRouter initialEntries={['/all']}>
        <LibraryProvider>
          <ImportProvider>
            <AllFics />
          </ImportProvider>
        </LibraryProvider>
      </MemoryRouter>,
    );
    // Removed fics are not in the default list, so the count is a little under 2,000.
    await waitFor(() => expect(screen.getByText(/^1,9\d\d fics$/)).toBeTruthy());
    const table = screen.getByRole('table');
    expect(Number(table.getAttribute('aria-rowcount'))).toBeGreaterThan(1900);
    const drawn = within(table).getAllByRole('row').filter((r) => r.getAttribute('aria-rowindex'));
    expect(drawn.length).toBeGreaterThan(0);
    expect(drawn.length).toBeLessThan(80);
    // The first drawn row is the first fic, not the middle of the list.
    expect(drawn[0].getAttribute('aria-rowindex')).toBe('2');
  });
});
