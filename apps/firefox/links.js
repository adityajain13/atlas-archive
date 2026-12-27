// Which links are fics. The app checks again, so this only decides what gets a button.
'use strict';

// 'ao3-123' or 'ffnet-456', or null. The same fic has the same key whatever chapter the link names.
function ficKey(href) {
  let u;
  try {
    u = new URL(href);
  } catch {
    return null;
  }
  if (u.protocol !== 'https:' && u.protocol !== 'http:') return null;
  const host = u.hostname.replace(/^(www|m)\./, '');
  let m = null;
  if (host === 'archiveofourown.org') {
    m = /^\/(?:collections\/[^/]+\/)?works\/(\d+)(?:\/|$)/.exec(u.pathname);
    return m && `ao3-${m[1]}`;
  }
  if (host === 'fanfiction.net') {
    m = /^\/s\/(\d+)(?:\/|$)/.exec(u.pathname);
    return m && `ffnet-${m[1]}`;
  }
  return null;
}

// The plain address of a fic, with no chapter or anything else from the page's link.
function ficUrl(key) {
  const [site, number] = key.split('-');
  return site === 'ao3' ? `https://archiveofourown.org/works/${number}` : `https://www.fanfiction.net/s/${number}/1/`;
}
