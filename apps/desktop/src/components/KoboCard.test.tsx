import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { api } from '../api';
import type { KoboView } from '../api/types';
import { KoboCard } from './KoboCard';

const KOBO: KoboView = { connected: true, name: 'Kobo Clara', running: false, done: 0, total: 0, last: null, problem: null };
afterEach(() => vi.restoreAllMocks());

function show(over: Partial<KoboView>) {
  vi.spyOn(api, 'koboState').mockResolvedValue({ ...KOBO, ...over });
  vi.spyOn(api, 'onKoboChanged').mockResolvedValue(() => {});
  render(<KoboCard />);
}

it('a stopped copy can be started again, and a problem with that is shown', async () => {
  const copy = vi.spyOn(api, 'koboSync').mockResolvedValueOnce().mockRejectedValueOnce(new Error('No Kobo is connected.'));
  show({});
  await userEvent.click(await screen.findByRole('button', { name: 'Copy now' }));
  expect(copy).toHaveBeenCalledTimes(1);
  await userEvent.click(screen.getByRole('button', { name: 'Copy now' }));
  expect(await screen.findByText('No Kobo is connected.')).toBeTruthy();
});

it('offers only Stop during a copy, and nothing without a Kobo', async () => {
  show({ running: true });
  expect(await screen.findByRole('button', { name: 'Stop' })).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Copy now' })).toBeNull();
  document.body.innerHTML = '';
  show({ connected: false });
  await screen.findByText('Plug in your Kobo and it fills itself.');
  expect(screen.queryByRole('button')).toBeNull();
});
