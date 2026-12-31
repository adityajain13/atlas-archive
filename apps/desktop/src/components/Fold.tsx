import type { ReactNode } from 'react';
import { formatNumber } from '../lib/format';

// A row over the full width that opens what is under it. The arrow turns when it is open.
export function Fold({ label, count, className = '', children }: { label: string; count: number; className?: string; children: ReactNode }) {
  return (
    <details data-flip className={`fold group ${className}`}>
      <summary data-flip className="flex min-h-12 w-full cursor-pointer list-none items-center gap-2 rounded-2xl border border-line bg-surface px-4 py-2 text-base text-text hover:bg-line [&::-webkit-details-marker]:hidden">
        <span className="min-w-0">{label}</span>
        <span className="text-sm tabular-nums text-mossLight">{formatNumber(count)}</span>
        <svg viewBox="0 0 12 12" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className="ml-auto shrink-0 text-muted transition-transform group-open:rotate-180 motion-reduce:transition-none">
          <path d="M2.5 4.5 6 8l3.5-3.5" />
        </svg>
      </summary>
      {children}
    </details>
  );
}
