import { useState } from 'react';
import { api } from '../api';
import type { FicSummary } from '../api/types';

interface CoverProps {
  fic: Pick<FicSummary, 'title' | 'author' | 'cover' | 'fandoms'>;
  className?: string;
  eager?: boolean;
}

// The cover image from the library. If the image cannot be read, a flat card in the fandom's colour keeps the
// title and author in place, so a shelf never has a hole in it.
export function Cover({ fic, className = '', eager = false }: CoverProps) {
  const [failed, setFailed] = useState(false);
  const alt = `${fic.title}, ${fic.author}`;
  const colour = fic.fandoms[0]?.colour ?? '#33383a';
  if (failed || !fic.cover) {
    return (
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
    );
  }
  return (
    <img
      src={api.assetUrl(fic.cover)}
      alt={alt}
      loading={eager ? 'eager' : 'lazy'}
      onError={() => setFailed(true)}
      className={`no-callout aspect-[2/3] w-full rounded-lg object-cover ${className}`}
    />
  );
}
