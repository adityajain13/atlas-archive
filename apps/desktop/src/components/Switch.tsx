export function Switch({ on, labelledBy, onChange }: { on: boolean; labelledBy: string; onChange: () => void }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-labelledby={labelledBy}
      onClick={onChange}
      className={`relative inline-flex h-6 w-11 shrink-0 items-center rounded-full border border-fieldEdge after:absolute after:-inset-2.5 ${on ? 'bg-moss' : 'bg-field'}`}
    >
      <span className={`inline-block h-5 w-5 rounded-full bg-ink transition-transform ${on ? 'translate-x-5' : 'translate-x-0.5'}`} />
    </button>
  );
}
