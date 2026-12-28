// What changed between two versions of a line, word by word. A part with the same words on both sides has `old` equal
// to `new`; a changed part has the old words and the new ones.
export interface DiffPart {
  old: string;
  new: string;
}

const LONGEST = 600;

export function wordDiff(before: string, after: string): DiffPart[] {
  const a = before.split(/\s+/).filter(Boolean);
  const b = after.split(/\s+/).filter(Boolean);
  if (a.length > LONGEST || b.length > LONGEST) return [{ old: before, new: after }];

  // The longest run of words that both have, from each place on.
  const len = Array.from({ length: a.length + 1 }, () => new Uint16Array(b.length + 1));
  for (let i = a.length - 1; i >= 0; i -= 1)
    for (let j = b.length - 1; j >= 0; j -= 1) len[i][j] = a[i] === b[j] ? len[i + 1][j + 1] + 1 : Math.max(len[i + 1][j], len[i][j + 1]);

  const parts: { old: string[]; new: string[]; same: boolean }[] = [];
  const add = (same: boolean, o?: string, n?: string) => {
    let last = parts[parts.length - 1];
    if (!last || last.same !== same) parts.push((last = { old: [], new: [], same }));
    if (o !== undefined) last.old.push(o);
    if (n !== undefined) last.new.push(n);
  };
  let i = 0;
  let j = 0;
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) add(true, a[i++], b[j++]);
    else if (j >= b.length || (i < a.length && len[i + 1][j] >= len[i][j + 1])) add(false, a[i++]);
    else add(false, undefined, b[j++]);
  }
  return parts.map((p) => ({ old: p.old.join(' '), new: p.new.join(' ') }));
}
