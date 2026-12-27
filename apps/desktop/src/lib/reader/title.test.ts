import { describe, expect, it } from 'vitest';
import { startsWithTitle } from './title';

describe('startsWithTitle', () => {
  it('knows the title in its usual forms', () => {
    expect(startsWithTitle('<h2 data-b="0">1. Prologue</h2><p data-b="1">Rain.</p>', 'Prologue')).toBe(true);
    expect(startsWithTitle('<p data-b="0">Chapter 3: The Quay</p>', 'The Quay')).toBe(true);
    expect(startsWithTitle('<h1 data-b="0">Quay Ledger</h1><h2 data-b="1">Chapter 4</h2>', 'Chapter 4')).toBe(true);
  });
  it('does not take story text for a title', () => {
    expect(startsWithTitle('<p data-b="0">The Quay was empty that morning, and Mara liked it so.</p>', 'The Quay')).toBe(false);
    expect(startsWithTitle('<p data-b="0">Rain.</p>', 'Chapter 4')).toBe(false);
    expect(startsWithTitle('<h2 data-b="0">Chapter 5</h2>', 'Chapter 4')).toBe(false);
  });
});
