import { describe, expect, it } from 'vitest';
import { cleanFileName, exportFileName } from './fileName';

describe('file names for a saved copy', () => {
  it('takes out the characters Windows forbids', () => {
    expect(cleanFileName('a<b>c:d"e/f\\g|h?i*j')).toBe('abcdefghij');
  });
  it('drops control characters and tidies spaces', () => {
    expect(cleanFileName('Title\u0007   with   gaps ')).toBe('Title with gaps');
  });
  it('does not end in a dot or a space', () => {
    expect(cleanFileName('Ends with dots... ')).toBe('Ends with dots');
  });
  it('avoids reserved device names', () => {
    expect(cleanFileName('CON')).toBe('CON_');
    expect(cleanFileName('lpt1.txt')).toBe('lpt1.txt_');
    expect(cleanFileName('Console')).toBe('Console');
  });
  it('caps the length', () => {
    expect(cleanFileName('x'.repeat(300)).length).toBeLessThanOrEqual(180);
  });
  it('builds "Title - Author.epub"', () => {
    expect(exportFileName('The Ledger: Part 2', 'oldchalk')).toBe('The Ledger Part 2 - oldchalk.epub');
    expect(exportFileName('', '')).toBe('Fic.epub');
    expect(exportFileName('Only a title', '')).toBe('Only a title.epub');
  });
});
