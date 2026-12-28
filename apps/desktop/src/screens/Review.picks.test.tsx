import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, it, vi } from 'vitest';
import type { ComponentType } from 'react';

let App: ComponentType;
let api: typeof import('../api').api;
beforeEach(async () => {
  vi.resetModules();
  App = (await import('../App')).App;
  api = (await import('../api')).api;
  window.location.hash = '#/review';
  render(<App />);
  await screen.findAllByRole('list', { name: /^Parts to review in/ });
});

const rows = () => screen.getAllByRole('list', { name: /^Parts to review in/ }).flatMap((l) => within(l).getAllByRole('listitem'));
const bar = () => screen.queryByRole('region', { name: 'Selected parts' });

it('a press on a row picks it, a press on its buttons does not, and one answer goes to all of them', async () => {
  const user = userEvent.setup();
  const before = (await api.listReview()).length;
  const note = (row: HTMLElement) => row.querySelector('[data-note]') as HTMLElement;
  await user.click(within(rows()[0]).getByRole('button', { name: 'See in chapter' }));
  expect(bar()).toBeNull();
  await user.click(note(rows()[0]));
  await user.click(note(rows()[1]));
  await user.click(note(rows()[2]));
  await user.click(note(rows()[2]));
  expect(bar()?.textContent).toContain('2 selected');
  await user.click(within(bar() as HTMLElement).getByRole('button', { name: 'Cut' }));
  expect(rows()).toHaveLength(before - 2);
  expect(bar()).toBeNull();
  await waitFor(async () => expect((await api.listReview()).length).toBe(before - 2));
  // One Undo brings both back.
  await user.click(screen.getByRole('button', { name: 'Undo' }));
  await waitFor(() => expect(rows()).toHaveLength(before));
});

it('Shift picks the rows between, K keeps them and Escape lets go', async () => {
  const user = userEvent.setup();
  const before = rows().length;
  fireEvent.click(rows()[0]);
  fireEvent.click(rows()[3], { shiftKey: true });
  expect(bar()?.textContent).toContain('4 selected');
  await user.keyboard('{Escape}');
  expect(bar()).toBeNull();
  await user.click(within(rows()[1]).getByRole('checkbox'));
  await user.click(within(rows()[2]).getByRole('checkbox'));
  await user.keyboard('k');
  await waitFor(() => expect(rows()).toHaveLength(before - 2));
  expect(screen.getByRole('status').textContent).toContain('Kept 2 parts.');
});
