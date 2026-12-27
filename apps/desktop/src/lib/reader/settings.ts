// The reader's own settings, kept per device. A bad or old value falls back to its default, field by field.
export type Mode = 'scroll' | 'pages';
export type ThemeId = 'black' | 'grey' | 'sepia' | 'white';
export type Spacing = 'tight' | 'normal' | 'loose';
export type Margins = 'narrow' | 'normal' | 'wide';
export type SpreadPref = 'auto' | 'off';
// The thin line along the bottom while the bars are away.
export type ProgressPref = 'off' | 'chapter' | 'fic';

export interface ReaderSettings {
  mode: Mode;
  theme: ThemeId;
  font: string; // a bundled font id, or 'own:<id>' for a font the person added
  size: number; // px, 14 to 32
  spacing: Spacing;
  margins: Margins;
  justify: boolean;
  spread: SpreadPref;
  progress: ProgressPref;
}

export const SIZE_MIN = 14;
export const SIZE_MAX = 32;
export const LINE_SPACING: Record<Spacing, number> = { tight: 1.35, normal: 1.6, loose: 1.85 };
export const SPREAD_MIN_WIDTH = 1100;

export const BUNDLED_FONTS: { id: string; name: string; family: string }[] = [
  { id: 'bitter', name: 'Bitter', family: "'Bitter', Georgia, serif" },
  { id: 'merriweather', name: 'Merriweather', family: "'Merriweather', Georgia, serif" },
  { id: 'noto-sans', name: 'Noto Sans', family: "'Noto Sans', Arial, sans-serif" },
];

export const STORAGE_KEY = 'atlas-reader-settings-v1';

const MODES: Mode[] = ['scroll', 'pages'];
const THEMES: ThemeId[] = ['black', 'grey', 'sepia', 'white'];
const SPACINGS: Spacing[] = ['tight', 'normal', 'loose'];
const MARGINS: Margins[] = ['narrow', 'normal', 'wide'];
const SPREADS: SpreadPref[] = ['auto', 'off'];
const PROGRESS: ProgressPref[] = ['off', 'chapter', 'fic'];

// The default size is larger on a PC window, where the text column is wider.
export function defaultSettings(pc: boolean): ReaderSettings {
  return {
    mode: 'scroll',
    theme: 'black',
    font: 'bitter',
    size: pc ? 20 : 18,
    spacing: 'normal',
    margins: 'normal',
    justify: false,
    spread: 'auto',
    progress: 'chapter',
  };
}

function pick<T extends string>(value: unknown, allowed: T[], fallback: T): T {
  return typeof value === 'string' && (allowed as string[]).includes(value) ? (value as T) : fallback;
}

export function cleanSettings(raw: unknown, pc: boolean): ReaderSettings {
  const base = defaultSettings(pc);
  if (!raw || typeof raw !== 'object') return base;
  const r = raw as Record<string, unknown>;
  const size = typeof r.size === 'number' && Number.isInteger(r.size) && r.size >= SIZE_MIN && r.size <= SIZE_MAX ? r.size : base.size;
  const font = typeof r.font === 'string' && /^(bitter|merriweather|noto-sans|own:[A-Za-z0-9_-]{1,64})$/.test(r.font) ? r.font : base.font;
  return {
    mode: pick(r.mode, MODES, base.mode),
    theme: pick(r.theme, THEMES, base.theme),
    font,
    size,
    spacing: pick(r.spacing, SPACINGS, base.spacing),
    margins: pick(r.margins, MARGINS, base.margins),
    justify: typeof r.justify === 'boolean' ? r.justify : base.justify,
    spread: pick(r.spread, SPREADS, base.spread),
    progress: pick(r.progress, PROGRESS, base.progress),
  };
}

export function loadSettings(pc: boolean, storage: Storage | null = safeStorage()): ReaderSettings {
  try {
    const text = storage?.getItem(STORAGE_KEY);
    return text ? cleanSettings(JSON.parse(text), pc) : defaultSettings(pc);
  } catch {
    return defaultSettings(pc);
  }
}

export function saveSettings(settings: ReaderSettings, storage: Storage | null = safeStorage()): void {
  try {
    storage?.setItem(STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // A full or blocked store keeps the settings for this visit only.
  }
}

function safeStorage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}

export function fontFamily(font: string, ownName: string | null): string {
  if (font.startsWith('own:')) return ownName ? `'${ownName}', Georgia, serif` : BUNDLED_FONTS[0].family;
  return BUNDLED_FONTS.find((f) => f.id === font)?.family ?? BUNDLED_FONTS[0].family;
}
