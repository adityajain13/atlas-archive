import { useCallback, useRef, useState, type CSSProperties } from 'react';
import { Notice } from '../components/Notice';
import { TextSettings } from '../components/reader/Panels';
import { SettingsBack } from '../components/SettingsBack';
import { ownFamily } from '../lib/reader/fonts';
import { fontFamily, LINE_SPACING, loadSettings, saveSettings, type ReaderSettings } from '../lib/reader/settings';
import { themeOf } from '../lib/reader/themes';
import { useReaderFonts } from '../lib/reader/useReaderFonts';
import { useIsDesktop } from '../lib/useIsDesktop';

// The reader's text settings with no fic open. A few lines above them show what they do.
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
  const theme = themeOf(settings.theme);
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
        <div
          aria-label="Sample"
          role="group"
          className="overflow-hidden rounded-2xl border border-line p-5 lg:sticky lg:top-28 lg:p-10"
          // The theme and the text are the person's own choices, so they are set inline and not through a class.
          style={{
            background: theme.bg,
            color: theme.text,
            fontFamily: fontFamily(settings.font, own && fontOk.has(own) ? ownFamily(own) : null),
            fontSize: settings.size,
            lineHeight: LINE_SPACING[settings.spacing],
            textAlign: settings.justify ? 'justify' : 'left',
          }}
        >
          <p>
            The lamp on the harbour wall had been out for <em>three nights</em> before anyone asked who was meant to light it.
          </p>
          <p className="mt-4">
            “Not me,” said the ferryman, and he sounded <strong>very sure</strong>.
          </p>
        </div>
        <div className="rounded-2xl border border-line bg-surface p-5" style={vars}>
          <TextSettings settings={settings} onChange={change} {...fonts} spreadAvailable={wide} />
        </div>
      </div>
    </div>
  );
}
