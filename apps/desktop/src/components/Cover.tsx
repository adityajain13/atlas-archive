import { useState } from 'react';
import { api } from '../api';
import type { FicSummary } from '../api/types';

interface CoverProps {
  fic: Pick<FicSummary, 'title' | 'author' | 'cover' | 'fandoms'> & { progress?: number | null };
  className?: string;
  eager?: boolean;
}

// The cover image from the library. If the image cannot be read, a flat card in the fandom's colour keeps the
// title and author in place, so a shelf never has a hole in it. A fic partly read shows a thin line at the foot of
// its cover, and its accessible name says how far through it is.
export function Cover({ fic, className = '', eager = false }: CoverProps) {
  const [failed, setFailed] = useState(false);
  const started = fic.progress !== null && fic.progress !== undefined && fic.progress > 0 && fic.progress < 1;
  const percent = started ? Math.round((fic.progress as number) * 100) : 0;
  const alt = `${fic.title}, ${fic.author}${started ? `, ${percent}% read` : ''}`;
  const colour = fic.fandoms[0]?.colour ?? '#33383a';
  const line = started ? (
    <span aria-hidden="true" className="pointer-events-none absolute inset-x-0 bottom-0 h-1 overflow-hidden rounded-b-lg bg-ink/60">
      {/* The width is the reading progress, which is data, so it is set inline and not through a class. */}
      <span className="block h-full bg-moss" style={{ width: `${percent}%` }} />
    </span>
  ) : null;
  if (failed || !fic.cover) {
    return (
      <div className="relative w-full">
        <div
          role="img"
          aria-label={alt}
          // The fandom colour is data from the library, so it is set inline and not through a class.
          style={{ backgroundColor: colour }}
          className={`no-callout flex aspect-[2/3] w-full flex-col justify-between rounded-lg p-4 text-text ${className}`}
        >
          <span className="text-xs">{fic.fandoms[0]?.name ?? ''}</span>
          <span className="text-base font-semibold leading-tight">{fic.title}</span>
          <span className="text-xs">{fic.author}</span>
        </div>
        {line}
      </div>
    );
  }
  return (
    <div className="relative w-full">
      <img
        src={api.assetUrl(fic.cover)}
        alt={alt}
        loading={eager ? 'eager' : 'lazy'}
        onError={() => setFailed(true)}
        className={`no-callout aspect-[2/3] w-full rounded-lg object-cover ${className}`}
      />
      {line}
    </div>
  );
}
