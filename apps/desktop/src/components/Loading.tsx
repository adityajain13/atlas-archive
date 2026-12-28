// A small open book whose pages turn. It waits a moment before it shows, so that a quick load does not flash.
// The box holds the height of the content it stands in for, so the layout does not shift when the data arrives.
export function Loading({ label = 'Loading' }: { label?: string }) {
  return (
    <div role="status" className="loading flex min-h-[50vh] flex-col items-center justify-center gap-4 text-sm text-muted lg:text-base">
      <span className="book" aria-hidden="true">
        <i />
        <i />
        <i />
      </span>
      {label}
    </div>
  );
}
