import { render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import { ImportProvider } from '../state/ImportContext';
import { LibraryProvider } from '../state/LibraryContext';
import { Library } from './Library';
import { Review } from './Review';

// An empty library: no fics and no review items. The mock reads this when it is made, so set it before any test runs.
beforeAll(() => {
  vi.stubEnv('VITE_MOCK_EMPTY', '1');
});

function wrap(ui: React.ReactElement, path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <LibraryProvider>
        <ImportProvider>{ui}</ImportProvider>
      </LibraryProvider>
    </MemoryRouter>,
  );
}

describe('empty library', () => {
  it('shows the welcome with Add fics and the drop line', async () => {
    wrap(<Library />, '/library');
    expect(await screen.findByRole('heading', { name: 'Welcome to Fanfiction Archive' })).toBeTruthy();
    expect(screen.getByText(/Files or folders can be dropped anywhere in this window, a Calibre library folder included\./)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Add fics' })).toBeTruthy();
    expect(screen.queryByRole('heading', { name: 'Reading' })).toBeNull();
  });

  it('Review with nothing in it says so and draws no list', async () => {
    wrap(<Review />, '/review');
    expect(await screen.findByText('Nothing to review')).toBeTruthy();
    expect(screen.queryByRole('list', { name: /^Parts to review/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Accept all/ })).toBeNull();
    const panel = screen.getByText('Nothing to review').closest('div');
    expect(within(panel!).queryByRole('link')).toBeNull();
  });
});
