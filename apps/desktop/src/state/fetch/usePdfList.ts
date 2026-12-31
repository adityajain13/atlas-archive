import { useCallback, useRef, useState } from 'react';
import { api } from '../../api';
import { errorText } from '../../lib/errors';
import type { PdfUse } from './types';

// Makes fics out of PDFs that have no link, one after the other.
export function usePdfList() {
  const pdfLeft = useRef<string[]>([]);
  const [pdfUse, setPdfUse] = useState<PdfUse>({ left: [], made: 0, problems: {} });
  const usePdfs = useCallback((keys: string[]) => {
    const idle = pdfLeft.current.length === 0;
    const fresh = keys.filter((k) => !pdfLeft.current.includes(k));
    if (fresh.length === 0) return;
    pdfLeft.current = [...pdfLeft.current, ...fresh];
    setPdfUse((u) => ({
      ...u,
      left: pdfLeft.current,
      problems: Object.fromEntries(Object.entries(u.problems).filter(([k]) => !fresh.includes(k))),
    }));
    if (!idle) return;
    void (async () => {
      for (let key = pdfLeft.current[0]; key !== undefined; key = pdfLeft.current[0]) {
        const at = key;
        let problem: string | null = null;
        try {
          await api.wantedUsePdf(at);
        } catch (e) {
          problem = errorText(e, 'The PDF could not be used. Try again.');
        }
        pdfLeft.current = pdfLeft.current.filter((k) => k !== at);
        setPdfUse((u) => ({
          left: pdfLeft.current,
          made: problem === null ? u.made + 1 : u.made,
          problems: problem === null ? u.problems : { ...u.problems, [at]: problem },
        }));
      }
    })();
  }, []);

  return { pdfUse, usePdfs };
}
