// The four reading themes. Every colour is a hex value, so the contrast test can read them. The raised surface is
// for the bars and panels of the reader, so white is white all the way through.
import type { ThemeId } from './settings';

export interface Theme {
  id: ThemeId;
  name: string;
  bg: string;
  text: string;
  muted: string;
  link: string;
  raised: string;
}

export const THEMES: Theme[] = [
  { id: 'black', name: 'Black', bg: '#000000', text: '#e7e7ce', muted: '#9a9a86', link: '#c3d480', raised: '#141414' },
  { id: 'grey', name: 'Dark grey', bg: '#1c1e1d', text: '#dedbd2', muted: '#9c9a92', link: '#c3d480', raised: '#262928' },
  { id: 'sepia', name: 'Sepia', bg: '#f3e7cf', text: '#3b2f1e', muted: '#75664d', link: '#5a6b1c', raised: '#f8f0e0' },
  { id: 'white', name: 'White', bg: '#ffffff', text: '#1b1b1b', muted: '#5f5f5f', link: '#4c5c14', raised: '#f2f2f2' },
];

export function themeOf(id: ThemeId): Theme {
  return THEMES.find((t) => t.id === id) ?? THEMES[0];
}

// WCAG contrast ratio between two hex colours.
export function contrast(a: string, b: string): number {
  const la = luminance(a);
  const lb = luminance(b);
  const [hi, lo] = la > lb ? [la, lb] : [lb, la];
  return (hi + 0.05) / (lo + 0.05);
}

function luminance(hex: string): number {
  const n = parseInt(hex.slice(1), 16);
  const channel = (v: number) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel((n >> 16) & 255) + 0.7152 * channel((n >> 8) & 255) + 0.0722 * channel(n & 255);
}
