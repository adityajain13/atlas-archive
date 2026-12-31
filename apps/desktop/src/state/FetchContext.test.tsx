import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { describe, expect, it, vi, beforeEach } from 'vitest';
import { api } from '../api';
import { FAST_PACE } from '../lib/fetcher';
import { FetchProvider, useFetch } from './FetchContext';

// The imports and the site window are replaced: this test is about what the queue asks for after a restart.
vi.mock('./ImportContext', () => ({ useImport: () => ({ openSheet: () => {}, start: async () => {} }) }));
vi.mock('../api', () => {
  const noop = async () => () => {};
  return {
    fetchPace: () => FAST_PACE,
    api: {
      wantedNext: vi.fn(),
      wantedList: vi.fn(async () => []),
      wantedDone: vi.fn(async () => {}),
      wantedFailed: vi.fn(async () => ({ usedPdf: null })),
      wantedRemove: vi.fn(async () => {}),
      wantedRetry: vi.fn(async () => {}),
      wantedUsePdf: vi.fn(async () => 7),
      getFic: vi.fn(async () => ({ title: 'Invented PDF', cut_count: 2, review_count: 1 })),
      onWantedChanged: vi.fn(noop),
      onChecksTick: vi.fn(noop),
      onSyncChanged: vi.fn(noop),
      onLinksShared: vi.fn(noop),
      checksDue: vi.fn(async () => []),
      checkNow: vi.fn(),
      checkPage: vi.fn(),
      checkFailed: vi.fn(),
      syncState: vi.fn(async () => ({ peers: [] })),
      parseLinks: vi.fn(async () => []),
      fetchBegin: vi.fn(async () => {
        throw new Error('not in this test');
      }),
      fetchPage: vi.fn(),
      fetchDrop: vi.fn(),
      readSummary: vi.fn(),
      updateFic: vi.fn(),
      site: { open: vi.fn(), read: vi.fn(), show: vi.fn(), close: vi.fn(async () => {}), onCancelled: vi.fn(noop) },
    },
  };
});

function Probe() {
  const { rows, doCheck, usePdfNow } = useFetch();
  return (
    <ul>
      {rows.map((r) => (
        <li key={r.key}>
          {r.key} {r.state.status}
          <button aria-label={`check ${r.key}`} onClick={() => doCheck(r.key)} />
          <button aria-label={`pdf ${r.key}`} onClick={() => void usePdfNow(r.key)} />
        </li>
      ))}
    </ul>
  );
}

describe('the fetch queue after a restart', () => {
  beforeEach(() => {
    vi.mocked(api.wantedNext).mockReset();
    vi.mocked(api.wantedNext).mockResolvedValue(null);
  });

  it('asks the Rust half for the next wanted fic when the app starts, and gives it a row', async () => {
    // The list survives a restart: the first wanted fic is still waiting, so the queue picks it up without a paste.
    vi.mocked(api.wantedNext).mockResolvedValueOnce({
      key: 'ffnet-901',
      url: 'https://www.fanfiction.net/s/901/1/',
      site: 'ffnet',
      title: 'Invented Harbour Lights',
      from: 'link',
      state: 'waiting',
      reason: null,
      has_pdf: false,
    });
    render(
      <MemoryRouter><FetchProvider>
        <Probe />
      </FetchProvider></MemoryRouter>,
    );
    expect(await screen.findByText(/ffnet-901/)).toBeTruthy();
    expect(api.wantedNext).toHaveBeenCalled();
  });

  it('does not ask again while nothing is waiting in the list', async () => {
    vi.mocked(api.wantedNext).mockResolvedValue(null);
    render(
      <MemoryRouter><FetchProvider>
        <Probe />
      </FetchProvider></MemoryRouter>,
    );
    await waitFor(() => expect(api.wantedNext).toHaveBeenCalled());
    expect(screen.queryByText(/ffnet-/)).toBeNull();
  });
});

describe('a batch left alone overnight', () => {
  it('sets a fic that needs a person aside, gets all the others, and tries it again when asked', async () => {
    vi.useFakeTimers();
    try {
      const link = (site: 'ao3' | 'ffnet', n: number) => ({
        key: `${site}-${n}`, site, title: `Invented ${n}`, from: 'pdf', state: 'waiting', reason: null, has_pdf: true,
        url: site === 'ao3' ? `https://archiveofourown.org/works/${n}` : `https://www.fanfiction.net/s/${n}/1/`,
      });
      let list = [link('ffnet', 1), link('ffnet', 2), link('ao3', 3), link('ffnet', 4)];
      let person = false;
      const opened: string[] = [];
      const got: string[] = [];
      vi.mocked(api.wantedNext).mockImplementation(async (skip, resting) => (list.find((w) => !skip.includes(w.key) && !resting.includes(w.site)) ?? null) as never);
      vi.mocked(api.wantedList).mockImplementation(async () => list as never);
      vi.mocked(api.fetchBegin).mockImplementation(async (url) => ({ finished: null, next_url: url, wait_ms: 0, title: null, done: 0, total: null }) as never);
      vi.mocked(api.site.open).mockImplementation(async (url) => void opened.push(url));
      vi.mocked(api.site.read).mockImplementation(async () => {
        const url = opened[opened.length - 1];
        const stopped = url.includes('/s/1/') && !person;
        return { kind: stopped ? 'check' : 'fic', url, html: stopped ? null : '<p>made up</p>' } as never;
      });
      vi.mocked(api.fetchPage).mockImplementation(async (key) => {
        got.push(key);
        list = list.filter((w) => w.key !== key);
        return { finished: `/made-up/${key}.epub`, next_url: null, wait_ms: 0, title: null, done: 1, total: 1 } as never;
      });
      render(
        <MemoryRouter><FetchProvider>
          <Probe />
        </FetchProvider></MemoryRouter>,
      );
      await act(() => vi.advanceTimersByTimeAsync(FAST_PACE.neededLimitMs + 60_000));
      // FF.net rests a little, and AO3 goes on meanwhile.
      expect(got).toEqual(['ao3-3']);
      await act(() => vi.advanceTimersByTimeAsync(10 * 60_000));
      expect(got).toEqual(['ao3-3', 'ffnet-2', 'ffnet-4']);
      // It never came to the front of the screen by itself.
      expect(vi.mocked(api.site.show).mock.calls.some(([front]) => front)).toBe(false);

      person = true;
      const before = got.length;
      fireEvent.click(screen.getByLabelText('check ffnet-1'));
      await act(() => vi.advanceTimersByTimeAsync(30_000));
      expect(got.slice(before)).toEqual(['ffnet-1']);
    } finally {
      vi.useRealTimers();
    }
  });
});

it('stops asking the site and makes the fic from the PDF when the person says so', async () => {
  vi.mocked(api.wantedNext).mockReset();
  vi.mocked(api.wantedNext).mockResolvedValue(null);
  vi.mocked(api.wantedNext).mockResolvedValueOnce({
    key: 'ffnet-955', url: 'https://www.fanfiction.net/s/955/1/', site: 'ffnet', title: 'Invented', from: 'pdf', state: 'waiting', reason: null, has_pdf: true,
  });
  vi.mocked(api.fetchBegin).mockResolvedValueOnce({ key: 'ffnet-955', title: null, done: 0, total: null, next_url: 'https://www.fanfiction.net/s/955/1/', wait_ms: 60_000, finished: null } as never);
  render(
    <MemoryRouter><FetchProvider>
      <Probe />
    </FetchProvider></MemoryRouter>,
  );
  await screen.findByText(/ffnet-955 working/);
  fireEvent.click(screen.getByRole('button', { name: 'pdf ffnet-955' }));
  await screen.findByText(/ffnet-955 added/);
  await act(async () => {
    await new Promise((r) => setTimeout(r, 50));
  });
  expect(screen.getByText(/ffnet-955 added/)).toBeTruthy();
  expect(api.wantedUsePdf).toHaveBeenCalledWith('ffnet-955');
});
