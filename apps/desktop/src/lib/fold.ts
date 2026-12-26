// Search folding: accents and case do not matter. "Zoë" finds "zoe", "ZOË" finds "zoe".
export function fold(text: string): string {
  return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().trim();
}
