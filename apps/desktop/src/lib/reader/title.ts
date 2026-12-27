// Many fics start each chapter with its own title, some do not. The reader adds the title only when the text lacks it.
const plain = (s: string) =>
  s
    .toLowerCase()
    .replace(/\bchapter\b/g, ' ')
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .replace(/^\s*\d+\s+(?=\S)/, '')
    .trim();

// True when one of the first two blocks is the title, with or without "Chapter 3:" or "3." in front.
export function startsWithTitle(html: string, title: string): boolean {
  const want = plain(title);
  if (want === '') return false;
  // Only the start is read: this runs each time the chapter is drawn.
  const blocks = [...new DOMParser().parseFromString(html.slice(0, 3000), 'text/html').querySelectorAll('[data-b]')].slice(0, 2);
  return blocks.some((b) => {
    const text = b.textContent ?? '';
    return text.length <= title.length + 24 && plain(text) === want;
  });
}
