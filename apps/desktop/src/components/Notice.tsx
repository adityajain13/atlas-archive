import type { ReactNode } from 'react';
import { noticeCls } from './ui';

// An error or warning line. Errors are sentences the person can act on, from the backend.
export function Notice({ children, className = '' }: { children: ReactNode; className?: string }) {
  return (
    <div role="alert" className={`${noticeCls} ${className}`}>
      {children}
    </div>
  );
}
