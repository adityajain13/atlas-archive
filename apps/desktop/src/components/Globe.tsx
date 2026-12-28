// The globe of the app's icon, turning while fics are on their way.
export function Globe({ className = '' }: { className?: string }) {
  return (
    <span aria-hidden="true" className={`globe shrink-0 ${className}`}>
      <i />
      <i />
    </span>
  );
}
