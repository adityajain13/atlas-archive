// The bundled fonts. They are imported here, so only the reader's own chunk carries them (latin and latin-ext, regular
// and bold, upright and italic).
import '@fontsource/bitter/latin-400.css';
import '@fontsource/bitter/latin-400-italic.css';
import '@fontsource/bitter/latin-700.css';
import '@fontsource/bitter/latin-700-italic.css';
import '@fontsource/bitter/latin-ext-400.css';
import '@fontsource/bitter/latin-ext-400-italic.css';
import '@fontsource/bitter/latin-ext-700.css';
import '@fontsource/bitter/latin-ext-700-italic.css';
import '@fontsource/merriweather/latin-400.css';
import '@fontsource/merriweather/latin-400-italic.css';
import '@fontsource/merriweather/latin-700.css';
import '@fontsource/merriweather/latin-700-italic.css';
import '@fontsource/merriweather/latin-ext-400.css';
import '@fontsource/merriweather/latin-ext-400-italic.css';
import '@fontsource/merriweather/latin-ext-700.css';
import '@fontsource/merriweather/latin-ext-700-italic.css';
import '@fontsource/noto-sans/latin-400.css';
import '@fontsource/noto-sans/latin-400-italic.css';
import '@fontsource/noto-sans/latin-700.css';
import '@fontsource/noto-sans/latin-700-italic.css';
import '@fontsource/noto-sans/latin-ext-400.css';
import '@fontsource/noto-sans/latin-ext-400-italic.css';
import '@fontsource/noto-sans/latin-ext-700.css';
import '@fontsource/noto-sans/latin-ext-700-italic.css';

// Loads the person's own font files. A file that fails is named in the result, so the reader can fall back with a
// notice. The family is own-<id>, as the reader's CSS expects.
export async function loadOwnFont(id: string, url: string): Promise<boolean> {
  try {
    const face = new FontFace(`own-${id}`, `url("${url}")`);
    await face.load();
    document.fonts.add(face);
    return true;
  } catch {
    return false;
  }
}

export function ownFamily(id: string): string {
  return `own-${id}`;
}
