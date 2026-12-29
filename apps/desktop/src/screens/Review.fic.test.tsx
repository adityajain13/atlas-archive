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

it('a fic opened to look at its fixes stays on them, though it has a note to review', async () => {
  const fic = (await api.listFics()).find((f) => f.review_count > 0 && f.typos_unsure > 0);
  if (!fic) throw new Error('the sample library has no fic with both');
  const unsure = (await api.fixesList(fic.id)).filter((f) => f.state === 'unsure' && !f.answered);
  await api.fixesAnswer(unsure.map((f) => ({ fic_id: f.fic_id, key: f.key })), false);
  window.location.hash = `#/review?tab=typos&fic=${fic.id}`;
  render(<App />);
  await screen.findByRole('tab', { name: /Typos/ });
  await new Promise((r) => setTimeout(r, 1900));
  expect(screen.getByRole('tab', { name: /Typos/ }).getAttribute('aria-selected')).toBe('true');
}, 10000);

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

it('an edit made by hand can be kept, and then it leaves the list', async () => {
  const user = userEvent.setup();
  const fic = (await api.listFics())[0];
  for (const [a, b] of [['grey', 'gray'], ['hour', 'time'], ['quay', 'dock']]) await api.editEverywhere(fic.id, a, b);
  window.location.hash = `#/review?tab=typos&fic=${fic.id}`;
  render(<App />);
  const mine = async () => (await screen.findByRole('heading', { name: 'Your edits' })).parentElement as HTMLElement;
  await user.click(within(await mine()).getAllByRole('button', { name: 'Keep it' })[0]);
  await waitFor(async () => expect(within(await mine()).getAllByRole('listitem')).toHaveLength(2));
  await user.click(within(await mine()).getByRole('button', { name: 'Keep all my edits' }));
  await waitFor(() => expect(screen.queryByRole('heading', { name: 'Your edits' })).toBeNull());
  expect((await api.fixesList(fic.id)).filter((f) => f.kind === 'mine').every((f) => f.answered)).toBe(true);
});

it('a removed fic can be deleted for good, after a question', async () => {
  const user = userEvent.setup();
  const fic = (await api.listFics())[0];
  await api.removeFic(fic.id);
  window.location.hash = `#/fic/${fic.id}`;
  render(<App />);
  await user.click(await screen.findByRole('button', { name: 'Delete for good' }));
  const box = await screen.findByRole('alertdialog');
  expect((await api.listFics()).some((f) => f.id === fic.id)).toBe(true);
  await user.click(within(box).getByRole('button', { name: 'Delete for good' }));
  await waitFor(() => expect(window.location.hash).toMatch(/^#\/all/));
  expect((await api.listFics()).some((f) => f.id === fic.id)).toBe(false);
});
