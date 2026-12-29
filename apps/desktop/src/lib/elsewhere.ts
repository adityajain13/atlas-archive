// Looking for a fic on the other site, in the person's own browser. The app only makes the address of the search.
export type StorySite = 'ao3' | 'ffnet';

export const otherSite = (site: StorySite): StorySite => (site === 'ao3' ? 'ffnet' : 'ao3');

// Where to look for a fic: the other site, or both when it came from neither.
export function sitesToTry(site: string): StorySite[] {
  return site === 'ao3' || site === 'ffnet' ? [otherSite(site)] : ['ao3', 'ffnet'];
}

// Letters and numbers only: both searches read signs as orders.
function words(title: string): string {
  return title
    .replace(/['\u2019]/g, "'")
    .replace(/[^\p{L}\p{N}']+/gu, ' ')
    .trim();
}

export function searchUrl(site: StorySite, title: string | null): string {
  const q = title ? encodeURIComponent(words(title)) : '';
  if (site === 'ao3') return q ? `https://archiveofourown.org/works/search?work_search%5Btitle%5D=${q}` : 'https://archiveofourown.org/works/search';
  return q ? `https://www.fanfiction.net/search/?ready=1&type=story&keywords=${q}` : 'https://www.fanfiction.net/search/';
}

// What a wanted fic is called, when the app knows it: its own title, or the words at the end of an FF.net address.
export function knownTitle(title: string | null, url: string | null): string | null {
  if (title && !/^(AO3|FF\.net|Site) (story|work) \d+$/.test(title)) return title;
  const slug = /fanfiction\.net\/s\/\d+\/\d+\/([^/?#]+)/.exec(url ?? '')?.[1];
  if (!slug) return null;
  try {
    return words(decodeURIComponent(slug)) || null;
  } catch {
    return null;
  }
}
