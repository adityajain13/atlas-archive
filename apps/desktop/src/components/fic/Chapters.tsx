import { useState } from 'react';
import type { FicDetail } from '../../api/types';
import { formatNumber, plural } from '../../lib/format';
import { btnLinkText } from '../ui';

// Long lists start at this many rows, on every size.
const FIRST = 12;

export function Chapters({ list }: { list: FicDetail['chapter_list'] }) {
  const [all, setAll] = useState(false);
  return (
    <section aria-labelledby="chapters-heading" className="rounded-2xl border border-line bg-surface p-5 lg:p-6">
      <h2 id="chapters-heading" className="text-lg font-semibold tracking-tight lg:text-xl">
        Chapters
      </h2>
      <ol className="mt-4 divide-y divide-line">
        {(all ? list : list.slice(0, FIRST)).map((c) => (
          // Phones: the number and title share a line, and the words and marks sit under the title.
          <li key={c.index} className="flex flex-wrap items-baseline gap-x-4 gap-y-1 py-3 text-base">
            <span className="w-8 shrink-0 tabular-nums text-muted">{c.index}</span>
            <span className="min-w-0 flex-1">{c.title}</span>
            <span className="flex basis-full flex-wrap gap-x-4 pl-12 sm:basis-auto sm:pl-0">
              <span className="tabular-nums text-muted">{plural(c.words, 'word', 'words')}</span>
              {c.cuts > 0 && <span className="text-sm text-muted">{plural(c.cuts, 'cut', 'cuts')}</span>}
              {c.reviews > 0 && <span className="text-sm text-mossLight">{plural(c.reviews, 'part to review', 'parts to review')}</span>}
            </span>
          </li>
        ))}
      </ol>
      {list.length > FIRST && (
        <button type="button" onClick={() => setAll((v) => !v)} aria-expanded={all} className={`${btnLinkText} mt-3`}>
          {all ? 'Show fewer chapters' : `Show all ${formatNumber(list.length)} chapters`}
        </button>
      )}
    </section>
  );
}
