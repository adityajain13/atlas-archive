import type { ReactNode } from 'react';

// Shown when a review list is empty: three books land in a pile, and a tick is drawn over them.
export function AllDone({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="mt-8 rounded-2xl border border-line bg-surface p-8 text-center">
      <svg viewBox="0 0 96 84" width="96" height="84" aria-hidden="true" className="all-done mx-auto mb-5">
        <rect x="12" y="66" width="72" height="13" rx="2.5" fill="#525e30" />
        <rect x="19" y="52" width="60" height="13" rx="2.5" fill="#a9bd5f" />
        <rect x="15" y="38" width="64" height="13" rx="2.5" fill="#3d443f" />
        <path d="M35 17 L45 27 L63 6" fill="none" stroke="#cbdb93" strokeWidth="4" strokeLinecap="round" strokeLinejoin="round" pathLength="1" />
      </svg>
      <p className="text-xl font-semibold tracking-tight">{title}</p>
      {children}
    </div>
  );
}
