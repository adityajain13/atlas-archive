// A fic can have several pairings. The library keeps them in one line with a comma between, which never comes up inside
// a name on either site.
export function splitPairings(line: string | null): string[] {
  return (line ?? '')
    .split(',')
    .map((p) => p.trim())
    .filter(Boolean);
}

export function joinPairings(list: string[]): string | null {
  return list.join(', ') || null;
}

// "Ada/Ben" and "Ada /Ben" are written the way the library writes them.
export function tidyPairing(text: string): string {
  return text
    .split('/')
    .map((p) => p.trim())
    .filter(Boolean)
    .join(' / ');
}
