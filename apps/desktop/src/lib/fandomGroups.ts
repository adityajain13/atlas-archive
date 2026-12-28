import type { FandomRow } from '../api/types';

// Fandoms that go by many names on the sites. The first family that fits a name takes it.
const FAMILIES: { name: string; fits: RegExp }[] = [
  { name: 'Star Wars', fits: /\bstar wars\b|\bmandalorian\b|\bahsoka\b/i },
  { name: 'Star Trek', fits: /\bstar trek\b/i },
  {
    name: 'Marvel Cinematic Universe',
    fits: /\bmarvel\b|\bmcu\b|\bavengers\b|^(the )?(invincible )?iron man\b|^captain america\b|^thor\b|^black widow\b|^(the )?(incredible )?hulk\b|^guardians of the galaxy\b|^ant-man\b|^doctor strange\b|^black panther\b|^spider-man: (homecoming|far from|no way)|^agents of s\.?h\.?i\.?e\.?l\.?d|^agent carter\b|^hawkeye\b|^loki\b|^wandavision\b|\bwinter soldier\b/i,
  },
  { name: 'Harry Potter', fits: /\bharry potter\b|\bfantastic beasts\b|\bhogwarts\b/i },
  { name: 'DC', fits: /\bdc(u| comics| extended| universe)\b|\bdceu\b|\bbatman\b|\bsuperman\b|\bjustice league\b|\bwonder woman\b|\bteen titans\b|\byoung justice\b|^arrow\b|^the flash\b|^supergirl\b/i },
  { name: 'X-Men', fits: /\bx-men\b/i },
  { name: 'Doctor Who', fits: /\bdoctor who\b|\btorchwood\b|\bsarah jane adventures\b/i },
  { name: 'Tolkien', fits: /\btolkien\b|\blord of the rings\b|\bhobbit\b|\bsilmarillion\b|\bmiddle-earth\b/i },
  { name: 'Percy Jackson', fits: /\bpercy jackson\b|\bheroes of olympus\b|\btrials of apollo\b/i },
  { name: 'Stargate', fits: /\bstargate\b/i },
  { name: 'Avatar: The Last Airbender', fits: /\blast airbender\b|\blegend of korra\b/i },
  { name: 'A Song of Ice and Fire', fits: /\bgame of thrones\b|\bsong of ice and fire\b|\bhouse of the dragon\b/i },
  { name: 'Naruto', fits: /\bnaruto\b|\bboruto\b/i },
  { name: 'Pokémon', fits: /\bpok[eé]mon\b/i },
  { name: 'Sherlock Holmes', fits: /\bsherlock\b/i },
];

export interface FandomGroup {
  name: string;
  rows: FandomRow[];
}

// The part of a name before a subtitle: "Quay Song: The Return" and "Quay Song (Movie)" are both "Quay Song".
function stem(name: string): string {
  return name
    .replace(/\s*[:(].*$/, '')
    .replace(/^the\s+/i, '')
    .trim();
}

export function groupKey(g: FandomGroup): string {
  return [g.name, ...g.rows.map((r) => r.name).sort()].join('|').toLowerCase();
}

// Fandoms that look like one. Only an offer: the person sees the names and chooses.
export function similarFandoms(rows: FandomRow[]): FandomGroup[] {
  const groups = new Map<string, FandomGroup>();
  for (const r of rows) {
    const family = FAMILIES.find((f) => f.fits.test(r.name));
    const name = family?.name ?? stem(r.name);
    if (name.length < 3) continue;
    const key = name.toLowerCase();
    const g = groups.get(key) ?? { name, rows: [] };
    g.rows.push(r);
    groups.set(key, g);
  }
  return [...groups.values()].filter((g) => g.rows.length > 1).map((g) => ({ ...g, name: g.rows.find((r) => r.name.toLowerCase() === g.name.toLowerCase())?.name ?? g.name }));
}
