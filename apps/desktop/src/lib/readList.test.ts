import { readFileSync } from 'node:fs';
// @ts-expect-error jsdom comes with the tests and has no types here.
import { JSDOM } from 'jsdom';
import { expect, it } from 'vitest';

const SCRIPT = readFileSync('src-tauri/src/read_list.js', 'utf8');

function look(url: string, body: string) {
  const dom = new JSDOM(`<!doctype html><title>x</title><body>${body}</body>`, { url, runScripts: 'outside-only' });
  Object.defineProperty(dom.window.document, 'readyState', { value: 'complete' });
  return JSON.parse(dom.window.eval(`(${SCRIPT})()`) as string) as { kind: string; html: string | null; account: string | null };
}
const MENU = '<div id="greeting"><a href="/users/quay_reader">Hi, quay_reader!</a></div>';

it('a sign in page gives nothing but that it is one', () => {
  const ao3 = look('https://archiveofourown.org/users/login', '<div id="greeting"><a href="/users/login">Log In</a></div><input name="user" value="quay"><input type="password" value="secret">');
  expect(ao3).toEqual({ kind: 'sign_in', url: 'https://archiveofourown.org/users/login', html: null, account: null });
  const ff = look('https://www.fanfiction.net/login.php', 'Email <input name="email" value="a@b.c"><input type="password" value="secret">');
  expect([ff.kind, ff.html, ff.account]).toEqual(['sign_in', null, null]);
});

it('reads the bookmarks, and the name from the menu', () => {
  expect(look('https://archiveofourown.org/users/quay_reader', `${MENU}<div id="main">Home</div>`)).toMatchObject({ kind: 'signed_in', account: 'quay_reader', html: null });
  const list = look('https://archiveofourown.org/users/quay_reader/bookmarks?page=2', `${MENU}<div id="main"><h2 class="heading">3 Bookmarks by quay_reader</h2><form>Filters</form><ol><li class="bookmark">One</li></ol><ol class="pagination"><li class="next"></li></ol></div>`);
  expect(list.kind).toBe('list');
  expect(list.html).toContain('One');
  expect(list.html).toContain('pagination');
  expect(list.html).not.toContain('Filters');
});

it('reads the favourites from their page and from a profile, not the stories the person wrote', () => {
  const page = look('https://www.fanfiction.net/favorites/story.php', '<table><tr><td>Menu</td></tr><tr><td><a href="/s/7/1/Q">Q</a></td></tr></table><a href="/favorites/story.php?p=2">Next</a>');
  expect(page.kind).toBe('list');
  expect(page.html).toContain('/s/7/1/Q');
  expect(page.html).toContain('p=2');
  expect(page.html).not.toContain('Menu');
  const profile = look('https://www.fanfiction.net/u/5/ila', '<div class="z-list mystories">Mine</div><div class="z-list favstories">Kept</div>');
  expect(profile.html).toContain('Kept');
  expect(profile.html).not.toContain('Mine');
});

it('knows a human check', () => {
  expect(look('https://www.fanfiction.net/favorites/story.php', '<form id="challenge-form">Wait</form>').kind).toBe('check');
});
