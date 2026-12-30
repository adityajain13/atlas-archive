import { render, screen, waitFor } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { api } from '../api';
import type { FicSummary } from '../api/types';
import { LibraryProvider } from '../state/LibraryContext';
import { Opening } from './Opening';

it('stands over the app until the library is open, and then goes', async () => {
  let give: (list: FicSummary[]) => void = () => {};
  vi.spyOn(api, 'listFics').mockImplementation(() => new Promise((done) => (give = done)));
  render(
    <LibraryProvider>
      <Opening />
    </LibraryProvider>,
  );
  expect(screen.getByRole('status').textContent).toContain('Opening your library');
  give([]);
  await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
});
