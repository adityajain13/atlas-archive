import type { LinkView } from '../api/types';

// A fake of the Rust link finder, for the browser mock and tests. It takes AO3 work links and FF.net story links from
// free text, in order, once each. The Rust side is the real one.
const AO3 = /https?:\/\/(?:www\.|m\.)?archiveofourown\.org\/(?:collections\/[^/\s]+\/)?works\/(\d+)[^\s]*/g;
const FFNET = /https?:\/\/(?:www\.|m\.)?fanfiction\.net\/s\/(\d+)[^\s]*/g;

export function findLinks(text: string): LinkView[] {
  const found: { index: number; view: LinkView }[] = [];
  for (const m of text.matchAll(AO3)) {
    found.push({ index: m.index ?? 0, view: { key: `ao3-${m[1]}`, site: 'ao3', url: m[0], known: null } });
  }
  for (const m of text.matchAll(FFNET)) {
    found.push({ index: m.index ?? 0, view: { key: `ffnet-${m[1]}`, site: 'ffnet', url: m[0], known: null } });
  }
  found.sort((a, b) => a.index - b.index);
  const seen = new Set<string>();
  const out: LinkView[] = [];
  for (const f of found) {
    if (seen.has(f.view.key)) continue;
    seen.add(f.view.key);
    out.push(f.view);
  }
  return out;
}
