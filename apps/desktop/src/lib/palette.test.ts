import { describe, expect, it } from 'vitest';
import { FANDOM_PRESETS } from './palette';

// WCAG relative luminance and contrast, as in crates/archive-library/src/colour.rs.
function lum(hex: string): number {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const lin = c.map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
}
function contrast(a: string, b: string): number {
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}
function hue(hex: string): number {
  const r = parseInt(hex.slice(1, 3), 16) / 255;
  const g = parseInt(hex.slice(3, 5), 16) / 255;
  const b = parseInt(hex.slice(5, 7), 16) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  if (d === 0) return 0;
  let h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  h *= 60;
  return h < 0 ? h + 360 : h;
}

describe('fandom colour presets', () => {
  it('has sixteen colours, the same ones the library crate uses', () => {
    expect(FANDOM_PRESETS.map((p) => p.colour)).toEqual([
      '#1d2f4a', '#243b6b', '#1b3a57', '#3a4a5a', '#1f3d33', '#23463a', '#1c4a36', '#3b2a57',
      '#46305f', '#4a2a5c', '#4d2a45', '#5a2d4f', '#1b4448', '#1e5558', '#215a5e', '#2e3a46',
    ]);
  });

  it('each one gives the light text at least 4.5 to 1', () => {
    for (const p of FANDOM_PRESETS) expect(contrast('#ecebe6', p.colour), p.colour).toBeGreaterThanOrEqual(4.5);
  });

  it('has no reds, oranges or browns: every hue is between blue-green and plum', () => {
    for (const p of FANDOM_PRESETS) {
      const h = hue(p.colour);
      expect(h >= 150 && h <= 330, `${p.colour} has hue ${h.toFixed(0)}`).toBe(true);
    }
  });
});
