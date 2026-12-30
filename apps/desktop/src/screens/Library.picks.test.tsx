import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import { api } from '../api';
import { LibraryProvider } from '../state/LibraryContext';
import { FetchProvider } from '../state/FetchContext';
import { ImportProvider } from '../state/ImportContext';
import { SyncProvider } from '../state/SyncContext';
import { FicPage } from './FicPage';
import { Library } from './Library';
import { Settings } from './Settings';

const Where = () => <output data-testid="where">{useLocation().pathname}</output>;
function show(what = <Library />) {
  return render(
    <MemoryRouter initialEntries={['/library']}>
      <LibraryProvider>
        <SyncProvider>
          <ImportProvider>
            {what}
            <Where />
          </ImportProvider>
        </SyncProvider>
      </LibraryProvider>
    </MemoryRouter>,
  );
}
const bar = () => screen.queryByRole('region', { name: 'Selected fics' });
const covers = async () => {
  await screen.findAllByRole('checkbox', { name: /^Select / });
  return screen.getAllByRole('link').filter((a) => /\/fic\/\d+$/.test(a.getAttribute('href') ?? ''));
};

it('once picking has begun a press on a cover picks it and does not open it', async () => {
  const user = userEvent.setup();
  show();
  const all = await covers();
  await user.click(screen.getByRole('button', { name: 'Select' }));
  expect(within(bar()!).getByRole<HTMLButtonElement>('button', { name: 'Remove' }).disabled).toBe(true);
  await user.click(all[0]);
  await user.click(all[1]);
  expect(within(bar()!).getByText('2 selected')).toBeTruthy();
  expect(screen.getByTestId('where').textContent).toBe('/library');
  await user.keyboard('{Escape}');
  expect(bar()).toBeNull();
});

it('the picked covers change together', async () => {
  const user = userEvent.setup();
  show();
  const boxes = (await covers()) && screen.getAllByRole('checkbox', { name: /^Select / });
  const set = vi.spyOn(api, 'setReadingStatus');
  await user.click(boxes[0]);
  await user.click(boxes[1]);
  await user.click(within(bar()!).getByRole('button', { name: 'Mark read' }));
  await screen.findByText('2 fics marked read.');
  expect(set.mock.calls[0][0]).toHaveLength(2);
  expect(bar()).toBeNull();
});

it('a finger held on a cover picks it, and a finger that scrolls does not', async () => {
  show();
  const [first, second] = await covers();
  vi.useFakeTimers();
  // jsdom has no PointerEvent.
  const touch = (el: Element, type: string, clientY: number) =>
    fireEvent(el, Object.assign(new MouseEvent(type, { bubbles: true, clientX: 10, clientY }), { pointerType: 'touch', isPrimary: true }));
  const down = (el: Element) => touch(el, 'pointerdown', 10);
  down(first);
  touch(first, 'pointermove', 60);
  act(() => void vi.advanceTimersByTime(600));
  expect(bar()).toBeNull();
  down(second);
  act(() => void vi.advanceTimersByTime(600));
  touch(second, 'pointerup', 10);
  fireEvent.click(second);
  vi.useRealTimers();
  expect(within(bar()!).getByText('1 selected')).toBeTruthy();
  expect(screen.getByTestId('where').textContent).toBe('/library');
});

it('the pairing and the fandom of a fic lead to All fics', async () => {
  const fic = (await api.listFics()).find((f) => f.pairing && f.fandoms.length > 0 && !f.removed)!;
  render(
    <MemoryRouter initialEntries={[`/fic/${fic.id}`]}>
      <LibraryProvider>
        <SyncProvider>
          <ImportProvider>
            <FetchProvider>
              <Routes>
                <Route path="/fic/:id" element={<FicPage />} />
              </Routes>
            </FetchProvider>
          </ImportProvider>
        </SyncProvider>
      </LibraryProvider>
    </MemoryRouter>,
  );
  const link = await screen.findByRole('link', { name: fic.fandoms[0].name });
  expect(link.getAttribute('href')).toBe(`/all?fandom=${fic.fandoms[0].id}`);
  expect(screen.getAllByRole('link').some((a) => a.getAttribute('href')?.startsWith('/all?pairing='))).toBe(true);
});

it('Canadian spelling is turned off in Settings', async () => {
  const user = userEvent.setup();
  show(<Settings />);
  await user.click(await screen.findByRole('switch', { name: 'Canadian spelling' }));
  await waitFor(async () => expect(await api.spelling()).toBe(false));
});
