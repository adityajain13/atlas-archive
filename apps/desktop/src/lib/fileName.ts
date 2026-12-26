// Windows forbids these characters in a file name, and a name cannot end in a dot or a space.
const FORBIDDEN = /[<>:"/\\|?*\u0000-\u001f]/g;
const RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\..*)?$/i;

// A file name for an export: the title and author, with what Windows refuses taken out.
export function exportFileName(title: string, author: string): string {
  const parts = [cleanFileName(title), cleanFileName(author)].filter(Boolean);
  const base = parts.length ? parts.join(' - ') : 'Fic';
  return `${base}.epub`;
}

export function cleanFileName(name: string): string {
  let out = name.replace(FORBIDDEN, '').replace(/\s+/g, ' ').trim();
  out = out.replace(/[. ]+$/g, '').trim();
  if (out.length > 180) out = out.slice(0, 180).trim();
  if (RESERVED.test(out)) out = `${out}_`;
  return out;
}
