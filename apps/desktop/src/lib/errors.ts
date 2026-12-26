// Errors from the backend are plain sentences a person can act on. Anything else gets the fallback.
export function errorText(e: unknown, fallback = 'Something went wrong. Try again.'): string {
  if (typeof e === 'string' && e.trim()) return e;
  if (e instanceof Error && e.message.trim()) return e.message;
  return fallback;
}
