import { describe, expect, it } from 'vitest';
import { cleanSettings, defaultSettings, fontFamily, loadSettings, saveSettings, STORAGE_KEY } from './settings';

function memory(initial: Record<string, string> = {}): Storage {
  const data = new Map(Object.entries(initial));
  return {
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, v),
    removeItem: (k: string) => void data.delete(k),
    clear: () => data.clear(),
    key: () => null,
    get length() {
      return data.size;
    },
  } as Storage;
}

describe('reader settings', () => {
  it('defaults: scroll, black, Literata, 18 px on a phone and 20 px on a PC', () => {
    expect(defaultSettings(false)).toMatchObject({ mode: 'scroll', theme: 'black', font: 'literata', size: 18, spacing: 'normal', margins: 'normal', justify: false });
    expect(defaultSettings(true).size).toBe(20);
  });

  it('saves and loads what was saved', () => {
    const store = memory();
    const s = { ...defaultSettings(false), mode: 'pages' as const, theme: 'sepia' as const, size: 24, justify: true };
    saveSettings(s, store);
    expect(loadSettings(false, store)).toEqual(s);
  });

  it('bad JSON falls back to the defaults', () => {
    expect(loadSettings(false, memory({ [STORAGE_KEY]: '{not json' }))).toEqual(defaultSettings(false));
  });

  it('bad fields fall back one by one and keep the good ones', () => {
    const raw = { mode: 'diagonal', theme: 'white', size: 99, spacing: 'loose', justify: 'yes', font: 'own:abc-1' };
    expect(cleanSettings(raw, false)).toEqual({ ...defaultSettings(false), theme: 'white', spacing: 'loose', font: 'own:abc-1' });
  });

  it('a font id that is not safe is not used', () => {
    expect(cleanSettings({ font: '../../x' }, false).font).toBe('literata');
  });

  it('a blocked store still gives the defaults and does not throw', () => {
    const broken = {
      getItem: () => {
        throw new Error('blocked');
      },
      setItem: () => {
        throw new Error('blocked');
      },
    } as unknown as Storage;
    expect(loadSettings(false, broken)).toEqual(defaultSettings(false));
    expect(() => saveSettings(defaultSettings(false), broken)).not.toThrow();
  });

  it('an own font falls back to Literata until it loads', () => {
    expect(fontFamily('own:1', null)).toContain('Literata');
    expect(fontFamily('own:1', 'own-1')).toContain('own-1');
  });
});
