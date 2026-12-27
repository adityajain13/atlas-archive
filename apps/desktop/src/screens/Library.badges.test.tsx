import { render, screen, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { describe, expect, it, vi } from 'vitest';
import type { FicSummary } from '../api/types';
import { FIXTURE_FICS } from '../lib/fixtures';
import { Library } from './Library';

// One fic with both kinds of badge, and no other fic in the way.
const both: FicSummary = {
  ...FIXTURE_FICS[0],
  id: 501,
  title: 'Invented Lantern Road',
  reading_status: 'reading',
  new_chapters: 3,
  review_count: 2,
  removed: false,
};

vi.mock('../state/LibraryContext', () => ({
  useLibrary: () => ({ fics: [both], error: null, reload: async () => {}, reviewCount: 2, count: 1 }),
}));

describe('Library: both badges on one cover', () => {
  it('shows new first, then to review, and both are in the link name', () => {
    render(
      <MemoryRouter>
        <Library />
      </MemoryRouter>,
    );
    const link = screen.getByRole('link', { name: /Invented Lantern Road/ });
    const badges = within(link).getAllByText(/new$|to review$/);
    expect(badges.map((b) => b.textContent)).toEqual(['3 new', '2 to review']);
    expect(link.textContent).toContain('3 new');
    expect(link.textContent).toContain('2 to review');
  });
});
