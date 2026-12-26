import { describe, expect, it } from 'vitest';
import { fold } from './fold';
import { matchesSearch } from './filters';
import { FIXTURE_FICS } from './fixtures';

describe('search folding', () => {
  it('ignores case', () => {
    expect(fold('TIDEWATCH')).toBe('tidewatch');
  });
  it('ignores accents', () => {
    expect(fold('Zoë')).toBe('zoe');
    expect(fold('Ångström')).toBe('angstrom');
    expect(fold('zoe')).toBe(fold('ZOË'));
  });
  it('finds a fic by an unaccented search over an accented title or author', () => {
    const ange = FIXTURE_FICS.find((f) => f.title.startsWith('Ångström'))!;
    expect(matchesSearch(ange, 'angstrom')).toBe(true);
    const zoe = FIXTURE_FICS.find((f) => f.author.startsWith('Zoë'))!;
    expect(matchesSearch(zoe, 'ZOE harbour')).toBe(true);
    expect(matchesSearch(zoe, 'zoe tidewatch')).toBe(false);
    expect(matchesSearch(zoe, 'zoe')).toBe(true);
  });
  it('searches title, author, fandom and pairing, and nothing else', () => {
    const ledger = FIXTURE_FICS[0];
    expect(matchesSearch(ledger, 'stairs')).toBe(true);
    expect(matchesSearch(ledger, 'oldchalk')).toBe(true);
    expect(matchesSearch(ledger, 'tidewatch')).toBe(true);
    expect(matchesSearch(ledger, 'marlow')).toBe(true);
    expect(matchesSearch(ledger, 'saltroad')).toBe(false);
  });
  it('needs every typed word, in any field, in any order', () => {
    expect(matchesSearch(FIXTURE_FICS[0], 'tidewatch stairs')).toBe(true);
    expect(matchesSearch(FIXTURE_FICS[0], 'stairs marlow')).toBe(true);
    expect(matchesSearch(FIXTURE_FICS[0], 'stairs saltroad')).toBe(false);
  });
  it('matches everything for an empty search', () => {
    expect(matchesSearch(FIXTURE_FICS[0], '   ')).toBe(true);
  });
});
