import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, it, vi } from 'vitest';
import type { ComponentType } from 'react';

let App: ComponentType;
let api: typeof import('../api').api;
beforeEach(async () => {
  vi.resetModules();
  localStorage.clear();
  App = (await import('../App')).App;
  api = (await import('../api')).api;
});

it('merges two fandoms and takes one out again', async () => {
  const user = userEvent.setup();
  window.location.hash = '#/fandoms';
  render(<App />);
  const before = (await api.listFandoms()).map((f) => f.name);
  await user.click(await screen.findByRole('button', { name: 'Merge fandoms' }));
  const sheet = await screen.findByRole('dialog', { name: 'Merge fandoms' });
  expect((within(sheet).getByRole('button', { name: 'Merge' }) as HTMLButtonElement).disabled).toBe(true);
  await user.click(within(sheet).getByRole('checkbox', { name: /Tidewatch/ }));
  await user.click(within(sheet).getByRole('checkbox', { name: /Saltroad/ }));
  await user.clear(within(sheet).getByLabelText('Show them as'));
  await user.type(within(sheet).getByLabelText('Show them as'), 'Sea Stories');
  await user.click(within(sheet).getByRole('button', { name: 'Merge 2 fandoms' }));
  await user.click(await screen.findByRole('button', { name: '2 fandoms merged in' }));
  expect((await api.listFandoms()).map((f) => f.name)).not.toContain('Tidewatch');
  for (const _ of [1, 2]) {
    const list = await screen.findByRole('dialog', { name: 'Merged into Sea Stories' });
    await user.click(within(list).getAllByRole('button', { name: 'Take out' })[0]);
  }
  await waitFor(async () => expect((await api.listFandoms()).map((f) => f.name).sort()).toEqual([...before].sort()));
});

it('fics with no fandom are in Review, and one choice does several', async () => {
  const user = userEvent.setup();
  const none = (await api.listFics()).filter((f) => f.fandoms.length === 0 && !f.removed);
  expect(none.length).toBeGreaterThan(0);
  window.location.hash = '#/review?tab=fandoms';
  render(<App />);
  const box = await screen.findByRole('textbox', { name: 'Fandom' });
  if (none.length > 1) await user.click(screen.getByRole('button', { name: 'Tick all' }));
  // The name stays in the box: Save takes it.
  await user.type(box, 'Hollow Keep');
  await user.click(screen.getByRole('button', { name: /^Save for/ }));
  expect(await screen.findByText('Every fic has a fandom.')).toBeTruthy();
  expect((await api.getFic(none[0].id)).fandoms.map((f) => f.name)).toEqual(['Hollow Keep']);
});
