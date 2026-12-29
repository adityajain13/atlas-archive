import { act, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { api } from '../api';
import type { Recheck } from '../api/backend';
import { RecheckStatus } from './RecheckStatus';

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it('shows how far a recheck is, says when it is done, and goes away', async () => {
  vi.useFakeTimers();
  let tell: (p: Recheck) => void = () => {};
  vi.spyOn(api, 'onRecheck').mockImplementation(async (cb) => {
    tell = cb;
    return () => {};
  });
  render(<RecheckStatus />);
  await act(async () => {});
  act(() => tell({ done: 0, total: 1 }));
  act(() => tell({ done: 0, total: 0 }));
  expect(screen.queryByRole('progressbar')).toBeNull();

  act(() => tell({ done: 0, total: 240 }));
  act(() => tell({ done: 12, total: 240 }));
  expect(screen.getByText('12 of 240')).toBeTruthy();
  expect(screen.getByRole('progressbar').getAttribute('aria-valuenow')).toBe('12');

  act(() => tell({ done: 0, total: 0 }));
  expect(screen.getByRole('status').textContent).toBe('Every fic is rechecked.');
  act(() => void vi.advanceTimersByTime(5000));
  expect(screen.queryByRole('progressbar')).toBeNull();
});
