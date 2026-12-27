// Talks to the app through Firefox. Each question starts the app's small helper, which answers and ends.
'use strict';

const HOST = 'ca.adityajain.atlasarchive';
const FIC_LINKS = [
  '*://*.archiveofourown.org/works/*',
  '*://*.archiveofourown.org/collections/*/works/*',
  '*://*.fanfiction.net/s/*',
];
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

function badge(text, good) {
  void browser.action.setBadgeBackgroundColor({ color: good ? '#a9bd5f' : '#e0a93b' });
  void browser.action.setBadgeTextColor({ color: '#0f1110' });
  void browser.action.setBadgeText({ text });
  setTimeout(() => void browser.action.setBadgeText({ text: '' }), 4000);
}

function say(message) {
  void browser.notifications.create({ type: 'basic', iconUrl: 'icons/96.png', title: 'Fanfiction Archive', message });
}

// Sends the fics among these addresses. Buttons on open pages hear about it, so they change too.
async function send(hrefs) {
  const keys = [...new Set(hrefs.map(ficKey).filter(Boolean))];
  if (keys.length === 0) {
    badge('!', false);
    say('There is no AO3 or FF.net fic here.');
    return { ok: false, error: 'There is no AO3 or FF.net fic here.' };
  }
  const answer = await ask({ kind: 'add', links: keys.map(ficUrl) });
  if (!answer.ok) {
    badge('!', false);
    say(answer.error);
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
