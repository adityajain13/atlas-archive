// Puts a small button by each fic on AO3 and FF.net: the fic being read, and every fic in a list.
'use strict';

const LOOK = {
  send: ['Archive', 'Send to Fanfiction Archive'],
  sending: ['Sending', 'Sending to Fanfiction Archive'],
  sent: ['\u2713 Sent', 'Fanfiction Archive is getting this fic'],
  here: ['\u2713 In library', 'Already in Fanfiction Archive'],
  failed: ['Try again', 'It was not sent'],
};
const buttons = new Map(); // key: the buttons for that fic

function setLook(button, look, why) {
  const [text, title] = LOOK[look];
  button.dataset.look = look;
  button.textContent = text;
  button.title = why ?? title;
  button.disabled = look === 'sending' || look === 'sent' || look === 'here';
}

function setAll(key, look, why) {
  for (const b of buttons.get(key) ?? []) setLook(b, look, why);
}

function addButton(key, place) {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'fanfiction-archive-button';
  setLook(b, 'send');
  b.addEventListener('click', async (e) => {
    e.preventDefault();
    e.stopPropagation();
    setAll(key, 'sending');
    const answer = await browser.runtime.sendMessage({ kind: 'send', hrefs: [ficUrl(key)] }).catch(() => null);
    if (answer?.ok) setAll(key, 'sent');
    else setAll(key, 'failed', answer?.error);
  });
  place(b);
  buttons.set(key, [...(buttons.get(key) ?? []), b]);
}

// One line at the bottom of the page, gone after a few seconds.
function showLine(text) {
  document.querySelector('.fanfiction-archive-line')?.remove();
  const line = document.createElement('div');
  line.className = 'fanfiction-archive-line';
  line.setAttribute('role', 'status');
  line.textContent = text;
  document.body.append(line);
  setTimeout(() => line.remove(), 5000);
}

function findFics() {
  const here = ficKey(location.href);
  if (here) {
    // AO3's row of actions above the fic, or its title; FF.net's title on the full and the phone page.
    const row = document.querySelector('ul.work.navigation.actions');
    const title = document.querySelector('h2.title.heading, #profile_top > b.xcontrast_txt, #content > b');
    if (row) {
      const li = document.createElement('li');
      addButton(here, (b) => li.append(b));
      row.append(li);
    } else if (title) {
      addButton(here, (b) => title.after(b));
    }
  }
  // Lists: AO3's blurbs, FF.net's rows. The first link to a fic in each one is its title.
  for (const item of document.querySelectorAll('li.blurb, .z-list')) {
    const link = [...item.querySelectorAll('.heading a[href], a.stitle[href]')].find((a) => ficKey(a.href));
    if (!link) continue;
    // At the end of the line, after the author, so the title and the names stay together.
    const heading = link.closest('.heading');
    const author = [...item.querySelectorAll('a[href]')].find((x) => new URL(x.href).pathname.startsWith('/u/'));
    addButton(ficKey(link.href), (b) => (heading ? heading.append(b) : (author ?? link).after(b)));
  }
}

async function markKnown() {
  const keys = [...buttons.keys()];
  if (keys.length === 0) return;
  const answer = await browser.runtime.sendMessage({ kind: 'have', keys }).catch(() => null);
  for (const key of keys) {
    if (answer?.have?.[ficUrl(key)] === 'here') setAll(key, 'here');
  }
}

browser.runtime.onMessage.addListener((message) => {
  if (message?.kind === 'sent') for (const key of message.keys) setAll(key, 'sent');
  if (message?.kind === 'say') showLine(message.message);
});

findFics();
void markKnown();
// Coming back to the page: a fic sent earlier may be in the library by now.
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'visible') void markKnown();
});
