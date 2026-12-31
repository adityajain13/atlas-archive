// The reader scripts that run in the site window (apps/desktop/src-tauri/src/read_site.js and read_list.js).
// They are loaded with ?raw through a glob, so a build without them still runs: site reads then fail with a plain
// sentence instead of breaking the build.
const scripts = import.meta.glob('../../src-tauri/src/read_*.js', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const script = (name: string): string | null => Object.entries(scripts).find(([path]) => path.endsWith(name))?.[1].trim() || null;
export const READ_SITE_SCRIPT = script('/read_site.js');
export const READ_LIST_SCRIPT = script('/read_list.js');

// The phone runs the script as an expression that gives the JSON string, so the function body is called here.
export function readSiteExpression(script: string): string {
  return `(${script})()`;
}
