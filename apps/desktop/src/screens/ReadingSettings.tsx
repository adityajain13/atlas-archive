import { useCallback, useRef, useState, type CSSProperties } from 'react';
import { Notice } from '../components/Notice';
import { TextSettings } from '../components/reader/Panels';
import { Sample } from '../components/reader/Sample';
import { SettingsBack } from '../components/SettingsBack';
import { ownFamily } from '../lib/reader/fonts';
import { fontFamily, loadSettings, saveSettings, type ReaderSettings } from '../lib/reader/settings';
import { useReaderFonts } from '../lib/reader/useReaderFonts';
import { useIsDesktop } from '../lib/useIsDesktop';

// The reader's text settings with no fic open. A small reader beside them shows what they do.
export function ReadingSettings() {
  const wide = useIsDesktop();
  const [settings, setSettings] = useState<ReaderSettings>(() => loadSettings(wide));
  const now = useRef(settings);
  const [error, setError] = useState<string | null>(null);
  const change = useCallback((patch: Partial<ReaderSettings>) => {
    now.current = { ...now.current, ...patch };
    setSettings(now.current);
    saveSettings(now.current);
  }, []);
  const onFont = useCallback((font: string) => change({ font }), [change]);
  const { fontOk, ...fonts } = useReaderFonts(() => now.current.font, onFont, setError);

  const own = settings.font.startsWith('own:') ? settings.font.slice(4) : null;
  const vars = {
    '--r-bg': '#0f1110',
    '--r-text': '#ecebe6',
    '--r-muted': '#7d837c',
    '--r-link': '#c3d480',
  } as CSSProperties;

  return (
    <div>
      <header>
        <SettingsBack />
        <h1 className="text-4xl font-semibold tracking-tight lg:text-5xl">Reading</h1>
      </header>
      {error && <Notice className="mt-4">{error}</Notice>}
      <div className="mt-6 flex flex-col gap-6 lg:grid lg:grid-cols-[minmax(0,1fr)_26rem] lg:items-start lg:gap-10">
        {/* It stays in sight while the settings scroll, so that every change can be seen. */}
        <div className="sticky top-[61px] z-10 -my-2 bg-ink py-2 lg:top-28 lg:m-0 lg:bg-transparent lg:p-0">
          <Sample settings={settings} wide={wide} family={fontFamily(settings.font, own && fontOk.has(own) ? ownFamily(own) : null)} />
        </div>
        <div className="rounded-2xl border border-line bg-surface p-5" style={vars}>
          <TextSettings settings={settings} onChange={change} {...fonts} spreadAvailable={wide} />
        </div>
      </div>
    </div>
  );
}
