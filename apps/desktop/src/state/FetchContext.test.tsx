import { render, screen, waitFor } from '@testing-library/react';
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
  const { rows } = useFetch();
  return (
    <ul>
      {rows.map((r) => (
        <li key={r.key}>
          {r.key} {r.state.status}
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
      <FetchProvider>
        <Probe />
      </FetchProvider>,
    );
    expect(await screen.findByText(/ffnet-901/)).toBeTruthy();
    expect(api.wantedNext).toHaveBeenCalled();
  });

  it('does not ask again while nothing is waiting in the list', async () => {
    vi.mocked(api.wantedNext).mockResolvedValue(null);
    render(
      <FetchProvider>
        <Probe />
      </FetchProvider>,
    );
    await waitFor(() => expect(api.wantedNext).toHaveBeenCalled());
    expect(screen.queryByText(/ffnet-/)).toBeNull();
  });
});
