import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, it, vi } from 'vitest';
import type { ComponentType } from 'react';

let App: ComponentType;
let api: typeof import('../api').api;
beforeEach(async () => {
  vi.resetModules();
  App = (await import('../App')).App;
  api = (await import('../api')).api;
});

it('the review of a fic has its own parts alone, and goes back to the fic when they are done', async () => {
  const user = userEvent.setup();
  const fic = (await api.listFics()).find((f) => f.review_count > 0 && f.typos_unsure > 0);
  if (!fic) throw new Error('the sample library has no fic with both');
  window.location.hash = `#/fic/${fic.id}`;
  render(<App />);
  await user.click(await screen.findByRole('link', { name: new RegExp(`^Review ${fic.review_count + fic.typos_unsure} part`) }));

  const tab = (name: RegExp) => screen.getByRole('tab', { name });
  await screen.findAllByRole('list', { name: /^Parts to review in/ });
  expect(tab(/Notes/).textContent).toBe(`Notes${fic.review_count}`);
  expect(tab(/Typos/).textContent).toBe(`Typos${fic.typos_unsure}`);

  for (let i = 0; i < fic.review_count; i += 1) await user.click(screen.getAllByRole('button', { name: 'Keep' })[0]);
  // The notes are done: the typos come by themselves.
  await waitFor(() => expect(tab(/Typos/).getAttribute('aria-selected')).toBe('true'), { timeout: 2000 });
  for (let i = 0; i < fic.typos_unsure; i += 1) await user.click((await screen.findAllByRole('button', { name: 'Leave it' }))[0]);
  await waitFor(() => expect(window.location.hash).toBe(`#/fic/${fic.id}`), { timeout: 4000 });
  await waitFor(() => expect(within(document.body).queryByRole('link', { name: /^Review \d+ part/ })).toBeNull());
}, 15000);

it('an Undo after the last one keeps the review open', async () => {
  const user = userEvent.setup();
  const fic = (await api.listFics()).find((f) => f.review_count === 1 && f.typos_unsure === 0);
  if (!fic) throw new Error('the sample library has no fic with one note');
  window.location.hash = `#/review?fic=${fic.id}`;
  render(<App />);
  await user.click(await screen.findByRole('button', { name: 'Keep' }));
  await user.click(await screen.findByRole('button', { name: 'Undo' }));
  await screen.findByRole('button', { name: 'Keep' });
  await new Promise((r) => setTimeout(r, 1900));
  expect(window.location.hash).toBe(`#/review?fic=${fic.id}`);
}, 10000);
