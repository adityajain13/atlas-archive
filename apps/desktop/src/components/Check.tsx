// A checkbox drawn in the app's tokens. The 44px box is the hit area; the box itself is 20px.
export function Check({ label, checked, onChange }: { label: string; checked: boolean; onChange: () => void }) {
  return (
    <label className="inline-flex h-11 w-11 shrink-0 cursor-pointer items-center justify-center">
      <input type="checkbox" aria-label={label} checked={checked} onChange={onChange} className="atlas-check" />
    </label>
  );
}
