import { describe, expect, it } from 'vitest';
import { firstDirection, sortFics, sortTitle } from './sortFics';
import { FIXTURE_FICS } from './fixtures';

const titles = (list: { title: string }[]) => list.map((f) => f.title);

describe('sortFics', () => {
  it('ignores a leading The, A or An in titles', () => {
    expect(sortTitle('The Ledger')).toBe('Ledger');
    expect(sortTitle('An Orchard')).toBe('Orchard');
    expect(sortTitle('A Quiet Lantern')).toBe('Quiet Lantern');
    expect(sortTitle('Ananke')).toBe('Ananke');
    const sorted = titles(sortFics(FIXTURE_FICS, 'title', 'asc'));
    // "The Understudy" sorts under U, "An Orchard" under O, "A Quiet Lantern" under Q.
    expect(sorted.indexOf('An Orchard in Autumn')).toBeLessThan(sorted.indexOf('A Quiet Lantern'));
    expect(sorted.indexOf('Borrowed Weather')).toBeLessThan(sorted.indexOf('The Ledger Under the Stairs'));
  });

  it('sorts numbers numerically, largest first from the header', () => {
    expect(firstDirection('words')).toBe('desc');
    const sorted = sortFics(FIXTURE_FICS, 'words', 'desc').map((f) => f.words);
    expect(sorted[0]).toBe(250_000);
    expect(sorted).toEqual([...sorted].sort((a, b) => b - a));
  });

  it('sorts text A to Z first, and numbers inside text naturally', () => {
    expect(firstDirection('author')).toBe('asc');
    const list = [{ ...FIXTURE_FICS[0], id: 90, title: 'Part 10' }, { ...FIXTURE_FICS[0], id: 91, title: 'Part 9' }];
    expect(titles(sortFics(list, 'title', 'asc'))).toEqual(['Part 9', 'Part 10']);
  });

  it('folds accents when comparing text, so Zoë sorts as a Z word', () => {
    const names = sortFics(FIXTURE_FICS, 'author', 'asc').map((f) => f.author);
    expect(names[names.length - 1]).toBe('Zoë Harbour');
  });

  it('puts empty values last in either direction', () => {
    const asc = sortFics(FIXTURE_FICS, 'pairing', 'asc');
    const desc = sortFics(FIXTURE_FICS, 'pairing', 'desc');
    expect(asc[asc.length - 1].pairing).toBeNull();
    expect(desc[desc.length - 1].pairing).toBeNull();
    const fandom = sortFics(FIXTURE_FICS, 'fandom', 'desc');
    expect(fandom[fandom.length - 1].fandoms).toHaveLength(0);
  });

  it('orders status and reading by their own ranks', () => {
    const status = sortFics(FIXTURE_FICS, 'status', 'asc').map((f) => f.fic_status);
    expect(status[0]).toBe('finished');
    const reading = sortFics(FIXTURE_FICS, 'reading', 'asc').map((f) => f.reading_status);
    expect(reading[0]).toBe('to_read');
    expect(reading[reading.length - 1]).toBe('read');
  });

  it('does not change the list it was given', () => {
    const copy = [...FIXTURE_FICS];
    sortFics(FIXTURE_FICS, 'title', 'desc');
    expect(FIXTURE_FICS).toEqual(copy);
  });
});
