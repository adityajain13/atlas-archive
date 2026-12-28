import { chipCls, fieldCls } from './ui';

interface PillInputProps {
  id: string;
  // The visible name of the field.
  label: string;
  // What one of them is called: "fandom", "pairing".
  one: string;
  values: string[];
  onChange: (values: string[]) => void;
  // The text in the box. The caller holds it, so that a name still in the box is not lost on Save (see withTyped).
  text: string;
  onText: (text: string) => void;
  // Names to offer while typing.
  known: string[];
  tidy?: (text: string) => string;
}

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

function add(values: string[], name: string): string[] {
  return !name || values.some((v) => same(v, name)) ? values : [...values, name];
}

// The values with whatever is still typed in the box.
export function withTyped(values: string[], text: string, tidy: (t: string) => string = (t) => t.trim()): string[] {
  return text.split(',').reduce((list, part) => add(list, tidy(part)), values);
}

// A box to add names, with the chosen ones as pills under it.
export function PillInput({ id, label, one, values, onChange, text, onText, known, tidy = (t) => t.trim() }: PillInputProps) {
  const typed = text.trim();
  const offers = known.filter((n) => !values.some((v) => same(v, n)) && n.toLowerCase().includes(typed.toLowerCase()));
  const take = (next: string[]) => {
    onChange(next);
    onText('');
  };
  return (
    <div className="flex flex-col gap-2">
      <label htmlFor={id} className="text-sm text-muted lg:text-base">
        {label}
      </label>
      <input
        id={id}
        placeholder={`Add a ${one}`}
        value={text}
        autoComplete="off"
        onChange={(e) => onText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && typed) {
            e.preventDefault();
            take(withTyped(values, text, tidy));
          }
        }}
        className={fieldCls}
      />
      {typed && (
        <ul aria-label={`Suggestions: ${one}`} className="flex flex-wrap gap-2">
          {offers.slice(0, 6).map((name) => (
            <li key={name}>
              <button type="button" onClick={() => take(add(values, name))} className={chipCls}>
                {name}
              </button>
            </li>
          ))}
          {!offers.some((n) => same(n, typed)) && (
            <li>
              <button type="button" onClick={() => take(withTyped(values, text, tidy))} className={chipCls}>
                Add “{typed}”
              </button>
            </li>
          )}
        </ul>
      )}
      {values.length > 0 && (
        <ul aria-label={label} className="flex flex-wrap gap-2">
          {values.map((name) => (
            <li key={name} className="max-w-full">
              <button
                type="button"
                onClick={() => onChange(values.filter((v) => v !== name))}
                aria-label={`Remove ${one} ${name}`}
                className="inline-flex min-h-11 max-w-full items-center gap-2 rounded-full border border-line px-4 py-2 text-left text-sm hover:bg-line lg:text-base"
              >
                <span className="min-w-0 break-words">{name}</span>
                <span aria-hidden="true" className="text-muted">
                  ×
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
