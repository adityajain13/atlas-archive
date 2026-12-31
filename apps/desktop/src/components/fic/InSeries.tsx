import { Link } from 'react-router-dom';
import type { FicDetail } from '../../api/types';
import { formatNumber } from '../../lib/format';
import { READING_LABEL } from '../../lib/labels';
import { membersOf, seriesKey } from '../../lib/series';
import { useLibrary } from '../../state/LibraryContext';
import { btnLinkText } from '../ui';

// The series of a fic, with the parts that are in the library, in order.
export function InSeries({ detail }: { detail: FicDetail }) {
  const { fics } = useLibrary();
  if (detail.series.length === 0) return null;
  return (
    <>
      {detail.series.map((s) => {
        const key = seriesKey(s);
        const parts = membersOf(fics ?? [], key);
        return (
          <section key={key} aria-label={s.name} className="rounded-2xl border border-line bg-surface p-4">
            <div className="flex flex-wrap items-center justify-between gap-x-4">
              <p className="min-w-0 text-base">
                Part {formatNumber(s.part)} of <span className="font-medium">{s.name}</span>
              </p>
              {s.number && (
                <Link to={`/mine/series-${s.number}`} className={btnLinkText}>
                  Get the other parts
                </Link>
              )}
            </div>
            {parts.length > 1 && (
              <ol className="mt-1 flex flex-col">
                {parts.map((f) => {
                  const here = f.id === detail.id;
                  const line = (
                    <>
                      <span className="w-6 shrink-0 text-right tabular-nums text-muted">{f.series.find((x) => seriesKey(x) === key)?.part}</span>
                      <span className={`min-w-0 flex-1 truncate ${here ? 'text-mossLight' : ''}`}>{f.title}</span>
                      <span className="shrink-0 text-sm text-muted">{READING_LABEL[f.reading_status]}</span>
                    </>
                  );
                  const cls = 'flex min-h-11 items-center gap-3 rounded-lg px-2 text-base';
                  return (
                    <li key={f.id} aria-current={here || undefined}>
                      {here ? (
                        <span className={cls}>{line}</span>
                      ) : (
                        <Link to={`/fic/${f.id}`} className={`${cls} hover:bg-line/40`}>
                          {line}
                        </Link>
                      )}
                    </li>
                  );
                })}
              </ol>
            )}
          </section>
        );
      })}
    </>
  );
}
