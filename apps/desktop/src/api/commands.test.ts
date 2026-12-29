import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, it } from 'vitest';

// The page and the Rust side meet only in names and argument names, which no compiler checks. This reads both.
const RUST = join(__dirname, '../../src-tauri/src');

function rustCommands(): Map<string, { all: Set<string>; needed: Set<string> }> {
  const out = new Map<string, { all: Set<string>; needed: Set<string> }>();
  for (const file of readdirSync(RUST).filter((f) => f.endsWith('.rs'))) {
    const text = readFileSync(join(RUST, file), 'utf8');
    for (const m of text.matchAll(/#\[tauri::command\]\s*(?:pub )?(?:async )?fn (\w+)\s*\(([\s\S]*?)\)\s*(?:->|\{)/g)) {
      const all = new Set<string>();
      const needed = new Set<string>();
      for (const arg of m[2].matchAll(/(\w+)\s*:\s*(?!:)([\w:]+)/g)) {
        if (/^(AppHandle|State|tauri::)/.test(arg[2])) continue;
        const name = arg[1].replace(/_(\w)/g, (_, c: string) => c.toUpperCase());
        all.add(name);
        if (arg[2] !== 'Option') needed.add(name);
      }
      // A command written once for the PC and once for the phone is the same command.
      if (!out.has(m[1]) || out.get(m[1])!.all.size < all.size) out.set(m[1], { all, needed });
    }
  }
  return out;
}

it('every call from the page names a real command and gives it the arguments it asks for', () => {
  const rust = rustCommands();
  const wrong: string[] = [];
  let calls = 0;
  for (const file of ['tauri.ts', 'android.ts']) {
    const text = readFileSync(join(__dirname, file), 'utf8');
    for (const m of text.matchAll(/invoke(?:<[^(]*>)?\(\s*'(\w+)'\s*(?:,\s*\{([^}]*)\})?/g)) {
      calls += 1;
      const command = rust.get(m[1]);
      if (!command) {
        wrong.push(`${m[1]} is not in Rust`);
        continue;
      }
      const given = (m[2] ?? '').split(',').map((a) => a.split(':')[0].trim()).filter(Boolean);
      for (const a of given) if (!command.all.has(a)) wrong.push(`${m[1]} does not know ${a}`);
      for (const a of command.needed) if (!given.includes(a)) wrong.push(`${m[1]} needs ${a}`);
    }
  }
  expect(calls).toBeGreaterThan(50);
  expect(wrong).toEqual([]);
});

// Tauri refuses a command that is not on both of these lists, and only when it is used in the real app.
it('every command that Rust offers is one the page may use', () => {
  const read = (file: string) => readFileSync(join(RUST, '..', file), 'utf8');
  const handler = read('src/lib.rs').match(/generate_handler!\[([\s\S]*?)\n\s*\]\)/)?.[1] ?? '';
  const offered = [...handler.matchAll(/^\s*(?:\w+::)*(\w+),?$/gm)].map((m) => m[1]);
  const build = read('build.rs');
  const allowed: string[] = JSON.parse(read('capabilities/main.json')).permissions;
  expect(offered.length).toBeGreaterThan(80);
  expect(offered.filter((c) => !build.includes(`"${c}"`))).toEqual([]);
  expect(offered.filter((c) => !allowed.includes(`allow-${c.replace(/_/g, '-')}`))).toEqual([]);
});
