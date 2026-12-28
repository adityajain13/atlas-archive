// The globe of the app's icon, turning while fics are on their way.
export function Globe({ className = '' }: { className?: string }) {
  return (
    <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.25" aria-hidden="true" className={`globe shrink-0 ${className}`}>
      <circle cx="8" cy="8" r="6.5" />
      <path d="M1.5 8h13" />
      <ellipse cx="8" cy="8" rx="6.5" ry="6.5" />
      <ellipse cx="8" cy="8" rx="6.5" ry="6.5" />
    </svg>
  );
}
