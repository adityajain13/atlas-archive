const wordFormat = new Intl.NumberFormat('en-US');
const dateFormat = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', year: 'numeric' });

// Numbers with commas: 187,000.
export function formatNumber(n: number): string {
  return wordFormat.format(n);
}

// Dates as "Dec 28, 2026". An ISO timestamp from the backend is turned into that form; anything else is shown as given.
export function formatDate(value: string | null): string {
  if (!value) return '';
  const d = new Date(value);
  if (Number.isNaN(d.getTime())) return value;
  return dateFormat.format(d);
}

export function plural(n: number, one: string, many: string = `${one}s`): string {
  return `${formatNumber(n)} ${n === 1 ? one : many}`;
}

// Short reasons as sentences: each starts with a capital and ends with a stop.
export function sentences(parts: string[]): string[] {
  return parts.filter(Boolean).map((p) => {
    const text = p.charAt(0).toUpperCase() + p.slice(1);
    return /[.!?]$/.test(text) ? text : `${text}.`;
  });
}
