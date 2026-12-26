// Keeps the UI on Tailwind's built-in scales. Font sizes, corner radii and letter-spacing come from Tailwind's own
// classes; colours come from tailwind.config.js. A hand-typed value such as text-[15px] or a hex colour in a class
// fails here. Inline styles that carry data (a fandom colour) are not classes and are not checked.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';

const SRC = join(process.cwd(), 'src');

function sourceFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sourceFiles(path);
    return /\.tsx?$/.test(name) && !/\.test\.tsx?$/.test(name) ? [path] : [];
  });
}

const RULES: { name: string; pattern: RegExp; fix: string }[] = [
  { name: 'arbitrary font size', pattern: /\btext-\[\d+(px|rem|em)\]/g, fix: 'use text-xs, text-sm, text-base, text-lg, text-xl … text-5xl' },
  { name: 'arbitrary corner radius', pattern: /\brounded(-[a-z]{1,2})?-\[[^\]]+\]/g, fix: 'use rounded, rounded-lg, rounded-2xl or rounded-full' },
  { name: 'arbitrary letter-spacing', pattern: /\btracking-\[-?0\.0\d+em\]/g, fix: 'use tracking-tight or tracking-wider' },
  { name: 'hex colour in a class', pattern: /\b(?:bg|text|border|fill|stroke|ring|outline|decoration)-\[#[0-9a-fA-F]{3,8}\]/g, fix: 'add the colour to tailwind.config.js' },
];

// Buttons get their size from btnPrimary, btnSecondary, btnDanger (components/ui.ts). A caller adds layout only.
const BUTTON_SIZE = /`[^`]*\$\{btn(?:Primary|Secondary|Danger)\}[^`]*`/g;
const SIZE_CLASSES = /(?:^|\s)(?:min-)?h-\d+(?:\s|$)|(?:^|\s)px-\d+(?:\s|$)|(?:^|\s)text-(?:xs|sm|base|lg|xl)(?:\s|$)|(?:^|\s)rounded-\w+(?:\s|$)/;

describe('style scale', () => {
  const files = sourceFiles(SRC);

  it('finds the components', () => {
    expect(files.length).toBeGreaterThan(20);
  });

  for (const rule of RULES) {
    it(`has no ${rule.name}`, () => {
      const hits = files.flatMap((file) =>
        [...readFileSync(file, 'utf8').matchAll(rule.pattern)].map((m) => `${relative(SRC, file)}: ${m[0]}`),
      );
      expect(hits, `${rule.fix}:\n${hits.join('\n')}`).toEqual([]);
    });
  }

  it('leaves button sizes to the shared button styles', () => {
    const hits = files.flatMap((file) =>
      [...readFileSync(file, 'utf8').matchAll(BUTTON_SIZE)]
        .filter((m) => SIZE_CLASSES.test(m[0].replace(/\$\{[^}]+\}/g, ' ')))
        .map((m) => `${relative(SRC, file)}: ${m[0]}`),
    );
    expect(hits, `drop the height, padding, text size and radius; the btn styles carry them:\n${hits.join('\n')}`).toEqual([]);
  });
});
