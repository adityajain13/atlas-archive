// The reader script that runs in the site window (apps/desktop/src-tauri/src/read_site.js, written by the Rust side).
// It is loaded with ?raw through a glob, so a build without the file still runs: site reads then fail with a plain
// sentence instead of breaking the build.
const scripts = import.meta.glob('../../src-tauri/src/read_site.js', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

export const READ_SITE_SCRIPT: string | null = Object.values(scripts)[0]?.trim() || null;

// The phone runs the script as an expression that gives the JSON string, so the function body is called here.
export function readSiteExpression(script: string): string {
  return `(${script})()`;
}
