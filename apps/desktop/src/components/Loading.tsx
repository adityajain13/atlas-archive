// Holds the height of the content it stands in for, so the layout does not shift when the data arrives.
export function Loading({ label = 'Loading' }: { label?: string }) {
  return (
    <p role="status" className="min-h-[50vh] pt-8 text-sm text-muted lg:text-base">
      {label}
    </p>
  );
}
