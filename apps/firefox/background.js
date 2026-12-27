// Talks to the app through Firefox. Each question starts the app's small helper, which answers and ends.
'use strict';

const HOST = 'ca.adityajain.atlasarchive';
const FIC_LINKS = [
  '*://*.archiveofourown.org/works/*',
  '*://*.archiveofourown.org/collections/*/works/*',
  '*://*.fanfiction.net/s/*',
];
const NO_FIC = 'This page is not a fic. Open one on AO3 or FF.net first.';
const NO_APP = 'Open Fanfiction Archive on this PC once, then try again.';

async function ask(message) {
  let answer;
  try {
    answer = await browser.runtime.sendNativeMessage(HOST, message);
  } catch {
    return { ok: false, error: NO_APP };
  }
  return answer ?? { ok: false, error: NO_APP };
}

const TITLE = 'Send this fic to Fanfiction Archive';
let clearing = 0;

function badge(text, good) {
  void browser.action.setBadgeBackgroundColor({ color: good ? '#a9bd5f' : '#e0a93b' });
  void browser.action.setBadgeTextColor({ color: '#0f1110' });
  void browser.action.setBadgeText({ text });
  clearTimeout(clearing);
  clearing = setTimeout(() => {
    void browser.action.setBadgeText({ text: '' });
    void browser.action.setTitle({ title: TITLE });
  }, 6000);
}

// What went wrong: in words when the mouse rests on the toolbar button, and on the page itself for a few seconds when
// it is one of ours. Never a Windows notification: those stay until someone clears them.
async function say(message) {
  void browser.action.setTitle({ title: message });
  const [tab] = await browser.tabs.query({ active: true, lastFocusedWindow: true });
  if (tab) browser.tabs.sendMessage(tab.id, { kind: 'say', message }).catch(() => {});
}

// Sends the fics among these addresses. Buttons on open pages hear about it, so they change too.
async function send(hrefs) {
  const keys = [...new Set(hrefs.map(ficKey).filter(Boolean))];
  if (keys.length === 0) {
    badge('!', false);
    void say(NO_FIC);
    return { ok: false, error: NO_FIC };
  }
  const answer = await ask({ kind: 'add', links: keys.map(ficUrl) });
  if (!answer.ok) {
    badge('!', false);
    void say(answer.error);
    return answer;
  }
  badge(String(keys.length), true);
  for (const tab of await browser.tabs.query({ url: ['*://*.archiveofourown.org/*', '*://*.fanfiction.net/*'] })) {
    browser.tabs.sendMessage(tab.id, { kind: 'sent', keys }).catch(() => {});
  }
  return answer;
}

browser.action.onClicked.addListener((tab) => void send([tab.url ?? '']));

browser.runtime.onInstalled.addListener(() => {
  browser.menus.create({ id: 'link', title: 'Send fic to Fanfiction Archive', contexts: ['link'], targetUrlPatterns: FIC_LINKS });
  browser.menus.create({ id: 'tabs', title: 'Send every open fic', contexts: ['action'] });
});

browser.menus.onClicked.addListener(async (info) => {
  if (info.menuItemId === 'link') await send([info.linkUrl ?? '']);
  if (info.menuItemId === 'tabs') {
    const tabs = await browser.tabs.query({ url: FIC_LINKS });
    await send(tabs.map((t) => t.url ?? ''));
  }
});

browser.runtime.onMessage.addListener((message) => {
  if (message?.kind === 'send') return send(message.hrefs);
  if (message?.kind === 'have') return ask({ kind: 'have', links: message.keys.map(ficUrl) });
  return undefined;
});
