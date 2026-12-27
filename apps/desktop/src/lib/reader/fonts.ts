// The bundled fonts. They are imported here, so only the reader's own chunk carries them (latin and latin-ext, regular
// and bold, upright and italic).
import '@fontsource/literata/latin-400.css';
import '@fontsource/literata/latin-400-italic.css';
import '@fontsource/literata/latin-700.css';
import '@fontsource/literata/latin-700-italic.css';
import '@fontsource/literata/latin-ext-400.css';
import '@fontsource/literata/latin-ext-400-italic.css';
import '@fontsource/literata/latin-ext-700.css';
import '@fontsource/literata/latin-ext-700-italic.css';
import '@fontsource/source-serif-4/latin-400.css';
import '@fontsource/source-serif-4/latin-400-italic.css';
import '@fontsource/source-serif-4/latin-700.css';
import '@fontsource/source-serif-4/latin-700-italic.css';
import '@fontsource/source-serif-4/latin-ext-400.css';
import '@fontsource/source-serif-4/latin-ext-400-italic.css';
import '@fontsource/source-serif-4/latin-ext-700.css';
import '@fontsource/source-serif-4/latin-ext-700-italic.css';
import '@fontsource/atkinson-hyperlegible/latin-400.css';
import '@fontsource/atkinson-hyperlegible/latin-400-italic.css';
import '@fontsource/atkinson-hyperlegible/latin-700.css';
import '@fontsource/atkinson-hyperlegible/latin-700-italic.css';
import '@fontsource/atkinson-hyperlegible/latin-ext-400.css';
import '@fontsource/atkinson-hyperlegible/latin-ext-400-italic.css';
import '@fontsource/atkinson-hyperlegible/latin-ext-700.css';
import '@fontsource/atkinson-hyperlegible/latin-ext-700-italic.css';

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
