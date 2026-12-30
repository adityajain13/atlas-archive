import { useCallback, useEffect, useMemo, useState } from 'react';
import { api } from '../../api';
import type { FontRow } from '../../api/types';
import { errorText } from '../errors';
import { loadOwnFont } from './fonts';

// The fonts the person added. A font that fails to load falls back to Bitter with a notice.
export function useReaderFonts(chosen: () => string, onFont: (font: string) => void, onError: (text: string) => void) {
  const [fonts, setFonts] = useState<FontRow[]>([]);
  const [fontOk, setFontOk] = useState<Set<string>>(new Set());
  const [fontProblems, setFontProblems] = useState<string[]>([]);
  useEffect(() => {
    let live = true;
    api
      .fontsList()
      .then(async (list) => {
        if (!live) return;
        setFonts(list);
        const ok = new Set<string>();
        const bad: string[] = [];
        for (const f of list) {
          if (await loadOwnFont(f.id, api.assetUrl(f.path))) ok.add(f.id);
          else bad.push(f.name);
        }
        if (!live) return;
        setFontOk(ok);
        setFontProblems(bad.map((name) => `${name} could not be loaded. The text uses Bitter.`));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);

  const onAddFont = useCallback(() => {
    void api
      .pickFonts()
      .then(async (paths) => {
        if (!paths || paths.length === 0) return;
        const added = await api.fontsAdd(paths);
        setFonts(await api.fontsList());
        setFontProblems(added.problems);
        for (const f of added.added) {
          if (await loadOwnFont(f.id, api.assetUrl(f.path))) setFontOk((s) => new Set([...s, f.id]));
        }
        if (added.added.length > 0) onFont(`own:${added.added[0].id}`);
      })
      .catch((e: unknown) => onError(errorText(e, 'The font could not be added.')));
  }, [onFont, onError]);
  const onRemoveFont = (id: string) => {
    void api.fontsRemove(id).then(async () => {
      setFonts(await api.fontsList());
      if (chosen() === `own:${id}`) onFont('bitter');
    });
  };
  const badFonts = useMemo(() => new Set(fonts.filter((f) => !fontOk.has(f.id)).map((f) => f.id)), [fonts, fontOk]);
  return { fonts, fontOk, fontProblems, badFonts, onAddFont, onRemoveFont };
}
