import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createAndroidBackend, androidSite } from './android';

// A fake reader script, so the read path is exercised whatever the Rust side has written.
vi.mock('../lib/readSite', () => ({
  READ_SITE_SCRIPT: 'function () { return JSON.stringify({ kind: "fic", url: "u", html: "h" }); }',
  readSiteExpression: (s: string) => `(${s})()`,
}));

function bridge() {
  const calls: { name: string; args: unknown[] }[] = [];
  let shared = '';
  const b = {
    pickFiles: () => {},
    pickFolder: () => {},
    openBook: () => true,
    shareBook: () => {},
    saveBook: () => {},
    siteOpen: (url: string, title: string) => calls.push({ name: 'siteOpen', args: [url, title] }),
    siteRead: (script: string) => calls.push({ name: 'siteRead', args: [script] }),
    siteShow: (show: boolean) => calls.push({ name: 'siteShow', args: [show] }),
    siteClose: () => calls.push({ name: 'siteClose', args: [] }),
    workUpdate: () => {},
    workEnd: () => {},
    takeLinks: () => {
      const text = shared;
      shared = '';
      return text;
    },
  } satisfies AtlasAndroidBridge;
  return { b, calls, share: (text: string) => (shared = text) };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

beforeEach(() => {
  vi.useRealTimers();
});
afterEach(() => {
  delete window.AtlasAndroid;
  vi.useRealTimers();
});

describe('android: shared links', () => {
  it('takes what was shared at start, and calls back once with the text', async () => {
    const { b, share } = bridge();
    window.AtlasAndroid = b;
    share('https://archiveofourown.org/works/101');
    const cb = vi.fn();
    const unsubscribe = await createAndroidBackend().onLinksShared(cb);
    expect(cb).toHaveBeenCalledWith('https://archiveofourown.org/works/101');
    expect(cb).toHaveBeenCalledTimes(1);
    unsubscribe();
  });

  it('takes again on the shell event, and says nothing when nothing is shared', async () => {
    const { b, share } = bridge();
    window.AtlasAndroid = b;
    const cb = vi.fn();
    const unsubscribe = await createAndroidBackend().onLinksShared(cb);
    expect(cb).not.toHaveBeenCalled();

    share('https://www.fanfiction.net/s/201/1/');
    window.dispatchEvent(new Event('atlas-links'));
    expect(cb).toHaveBeenCalledWith('https://www.fanfiction.net/s/201/1/');

    unsubscribe();
    share('https://archiveofourown.org/works/9');
    window.dispatchEvent(new Event('atlas-links'));
    expect(cb).toHaveBeenCalledTimes(1);
  });
});

describe('android: the site window', () => {
  it('opens a fic page through the bridge with its title', async () => {
    const { b, calls } = bridge();
    window.AtlasAndroid = b;
    await androidSite.open('https://archiveofourown.org/works/1', 'ao3-1');
    expect(calls).toEqual([{ name: 'siteOpen', args: ['https://archiveofourown.org/works/1', 'ao3-1'] }]);
  });

  it('reads by running the reader script, and resolves with the answer event', async () => {
    const { b, calls } = bridge();
    window.AtlasAndroid = b;
    const read = androidSite.read();
    expect(calls).toEqual([{ name: 'siteRead', args: ['(function () { return JSON.stringify({ kind: "fic", url: "u", html: "h" }); })()'] }]);
    window.dispatchEvent(new CustomEvent('atlas-site', { detail: '{"kind":"fic","url":"https://x","html":"<dl></dl>"}' }));
    await expect(read).resolves.toEqual({ kind: 'fic', url: 'https://x', html: '<dl></dl>' });
  });

  it('a read the shell could not answer rejects with a plain sentence', async () => {
    window.AtlasAndroid = bridge().b;
    const read = androidSite.read();
    window.dispatchEvent(new CustomEvent('atlas-site', { detail: null }));
    await expect(read).rejects.toThrow('The site did not answer. Try again.');
  });

  it('a read with no answer in six seconds gives up', async () => {
    vi.useFakeTimers();
    window.AtlasAndroid = bridge().b;
    const read = androidSite.read();
    const failed = expect(read).rejects.toThrow('The site did not answer. Try again.');
    await vi.advanceTimersByTimeAsync(6000);
    await failed;
  });

  it('show and close go to the bridge', async () => {
    const { b, calls } = bridge();
    window.AtlasAndroid = b;
    await androidSite.show(true);
    await androidSite.close();
    expect(calls).toEqual([
      { name: 'siteShow', args: [true] },
      { name: 'siteClose', args: [] },
    ]);
  });

  it('the Cancel on the site page is heard, and unsubscribing stops it', async () => {
    window.AtlasAndroid = bridge().b;
    const cb = vi.fn();
    const unsubscribe = await androidSite.onCancelled(cb);
    window.dispatchEvent(new Event('atlas-site-cancelled'));
    expect(cb).toHaveBeenCalledTimes(1);
    unsubscribe();
    window.dispatchEvent(new Event('atlas-site-cancelled'));
    await settle();
    expect(cb).toHaveBeenCalledTimes(1);
  });
});
