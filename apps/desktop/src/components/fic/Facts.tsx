import { Fragment, type ReactNode } from 'react';
import { Link } from 'react-router-dom';

// All fics, filtered by one thing on this page.
export const allWith = (by: Record<string, string>) => `/all?${new URLSearchParams(by).toString()}`;

export function FactLinks({ items, between, none }: { items: { text: string; to: string }[]; between: string; none: string }) {
  if (items.length === 0) return <>{none}</>;
  return (
    <>
      {items.map((x, i) => (
        <Fragment key={x.to}>
          {i > 0 && <span className="text-muted">{between}</span>}
          <Link to={x.to} className="rounded py-1 text-mossLight hover:underline">
            {x.text}
          </Link>
        </Fragment>
      ))}
    </>
  );
}

export function Fact({ label, value }: { label: string; value: ReactNode }) {
  return (
    <div className="min-w-0">
      <dt className="text-sm text-muted lg:text-base">{label}</dt>
      <dd className="mt-1 [overflow-wrap:anywhere] text-base text-text">{value}</dd>
    </div>
  );
}
