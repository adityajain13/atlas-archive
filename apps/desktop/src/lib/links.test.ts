import { describe, expect, it } from 'vitest';
import { findLinks } from './links';

describe('the browser link finder', () => {
  it('finds AO3 and FF.net fic links in order, once each', () => {
    const text = 'see https://archiveofourown.org/works/101?view_adult=true and https://www.fanfiction.net/s/201/3/ then https://archiveofourown.org/works/101';
    expect(findLinks(text).map((l) => l.key)).toEqual(['ao3-101', 'ffnet-201']);
  });

  it('a series or a chapters link alone is not a fic link', () => {
    expect(findLinks('https://archiveofourown.org/series/9 https://www.fanfiction.net/u/5/')).toEqual([]);
  });
});
