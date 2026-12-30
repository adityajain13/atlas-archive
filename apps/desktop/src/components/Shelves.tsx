import { memo, type CSSProperties, type ReactElement } from 'react';

// Endless shelves of books, drawn in fine lines, behind every screen but the reader. Each shelf slides very slowly, and
// its neighbours the other way. All of it is decoration: it takes no presses and says nothing to a screen reader. Only
// transform moves, so nothing is laid out or painted again.

const MOSS = '#a9bd5f';
const CREAM = '#e7e7ce';
const SEA = '#6fa9c6';
const BRASS = '#cdb566';
const GREEN = '#7ea368';
const WOOD = '#b98658';
const SPINES = [MOSS, MOSS, MOSS, MOSS, CREAM, CREAM, CREAM, SEA, SEA, SEA, BRASS, BRASS, GREEN, GREEN, GREEN];

// One stretch of shelf, which repeats. The line of the shelf is at FLOOR.
const TILE = 1500;
const ROW = 196;
const FLOOR = 178;
const ROWS = 12; // enough for a tall window on a large screen
const KINDS = 5;

// The same books every time the app starts.
function dice(seed: number) {
  let a = seed * 0x9e3779b1;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// The lines of one shelf, by colour, so that a shelf is a handful of paths and not hundreds.
function shelf(seed: number): Map<string, string> {
  const next = dice(seed);
  const from = <T,>(list: readonly T[]): T => list[Math.floor(next() * list.length)];
  const between = (a: number, b: number) => Math.round(a + next() * (b - a));
  const lines = new Map<string, string>();
  const draw = (colour: string, d: string) => lines.set(colour, (lines.get(colour) ?? '') + d);

  let x = 0;
  while (x < TILE - 12) {
    const what = next();
    if (what < 0.03 && x < TILE - 110) {
      // A globe on its stand.
      const cx = x + 48;
      const cy = FLOOR - 58;
      draw(SEA, `M${cx} ${cy - 26}a26 26 0 1 1 0 52a26 26 0 1 1 0 -52zc-14 14 -14 38 0 52c14 -14 14 -38 0 -52M${cx - 26} ${cy}h52`);
      draw(BRASS, `M${cx - 12} ${cy - 32}a34 34 0 1 0 24 66M${cx} ${FLOOR - 24}v14M${cx - 18} ${FLOOR}q2 -10 18 -10q16 0 18 10z`);
      x += 98;
      continue;
    }
    if (what < 0.07 && x < TILE - 80) {
      // A book that leans on the one before it.
      const h = between(100, 128);
      const [sin, cos] = [Math.sin(0.24), Math.cos(0.24)];
      // Turned about its lower right corner, which stays on the shelf.
      const at = (px: number, py: number) => `${(x + 28 + (px - 24) * cos + py * sin).toFixed(1)} ${(FLOOR + (px - 24) * sin - py * cos).toFixed(1)}`;
      draw(from([CREAM, GREEN, SEA]), `M${at(0, 0)}L${at(24, 0)}L${at(24, h)}L${at(0, h)}zM${at(0, h - 16)}L${at(24, h - 16)}M${at(0, 16)}L${at(24, 16)}`);
      x += Math.ceil(24 + h * sin) + 6;
      continue;
    }
    const w = Math.min(from([16, 20, 24, 28, 34, 40]), TILE - x);
    const h = between(88, 150);
    const top = FLOOR - h;
    const [a, b, mid] = [x + 1, w - 2, x + w / 2];
    const band = (y: number) => `M${a} ${y}h${b}`;
    let d = `M${a} ${top}h${b}v${h}h${-b}z`;
    const look = next();
    if (look < 0.35) d += band(top + 14) + band(top + 20) + band(FLOOR - 16);
    else if (look < 0.6) d += band(top + 18) + band(Math.round(top + 18 + h * 0.34));
    else if (look < 0.8 && w >= 24) d += `M${mid} ${top + 20}l5 7l-5 7l-5 -7zM${mid} ${top + 46}V${FLOOR - 26}`;
    else d += band(FLOOR - 22) + band(FLOOR - 28);
    draw(from(SPINES), d);
    x += w;
  }
  draw(WOOD, `M0 ${FLOOR + 1}H${TILE}M0 ${FLOOR + 8}H${TILE}`);
  return lines;
}

// Drawn once, when the app starts.
const TILES: ReactElement[] = Array.from({ length: KINDS }, (_, k) => (
  <pattern key={k} id={`shelf-${k}`} width={TILE} height={ROW} patternUnits="userSpaceOnUse">
    {[...shelf(k + 3)].map(([colour, d]) => (
      <path key={colour} d={d} stroke={colour} />
    ))}
  </pattern>
));

export const Shelves = memo(function Shelves() {
  return (
    <div aria-hidden="true" className="shelves pointer-events-none fixed inset-0 -z-10 overflow-hidden">
      {Array.from({ length: ROWS }, (_, i) => (
        <svg
          key={i}
          fill="none"
          strokeWidth="1.4"
          strokeLinejoin="round"
          height={ROW}
          // Where a shelf is and how fast it goes is counted from its number, so it is set inline.
          style={{ top: i * ROW - 20, animationDuration: `${220 + 31 * (i % 4)}s`, animationDirection: i % 2 ? 'reverse' : 'normal', '--tile': `${TILE}px` } as CSSProperties}
          className="shelf-row absolute left-0"
        >
          {i < KINDS && <defs>{TILES[i]}</defs>}
          <rect width="100%" height="100%" fill={`url(#shelf-${i % KINDS})`} />
        </svg>
      ))}
    </div>
  );
});
