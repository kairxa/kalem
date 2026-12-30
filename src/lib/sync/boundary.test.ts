import { readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { describe, expect, it } from 'vitest';

const ROOT = resolve(__dirname, '../../..');
const SRC = join(ROOT, 'src');

interface Source {
  path: string;
  text: string;
}

const SEAM = 'src/lib/sync/hooks';
const SEAM_USERS = new Set(['src/main.ts', 'src/lib/components/settings/SettingsSheet.svelte', 'src/views/History.svelte']);
const STORE = 'src/lib/sync/capabilities.svelte';
const STORE_USERS = new Set(['src/App.svelte', 'src/lib/components/titlebar/Titlebar.svelte']);

function imports(text: string): string[] {
  const out: string[] = [];
  const re = /\b(import|export)\s+(type\s+)?(?:[^'"`;]*?\sfrom\s+)?['"]([^'"]+)['"]|\bimport\(\s*['"]([^'"]+)['"]\s*\)/g;
  for (const m of text.matchAll(re)) out.push(m[4] ?? m[3]);
  return out;
}

function targetOf(from: string, spec: string): string | null {
  const bare = spec.replace(/\?.*$/, '');
  if (!bare.startsWith('.')) return null;
  return relative(ROOT, resolve(ROOT, dirname(from), bare)).split(sep).join('/');
}

function isSeam(target: string): boolean {
  return target === SEAM || target === `${SEAM}.ts`;
}

function isStore(target: string): boolean {
  return target === STORE || target === `${STORE}.ts`;
}

function violations(files: Source[]): string[] {
  const out: string[] = [];
  for (const f of files) {
    if (f.path.startsWith('src/lib/ipc/types/')) continue;
    if (f.path.endsWith('.test.ts')) continue;
    const insideSync = f.path.startsWith('src/lib/sync/');
    for (const spec of imports(f.text)) {
      const target = targetOf(f.path, spec);
      if (!target || !target.startsWith('src/lib/sync/') || insideSync) continue;
      if (isSeam(target)) {
        if (!SEAM_USERS.has(f.path)) out.push(`${f.path}: imports the seam ${spec}`);
      } else if (isStore(target)) {
        if (!STORE_USERS.has(f.path)) out.push(`${f.path}: imports the capability store ${spec}`);
      } else {
        out.push(`${f.path}: imports ${spec}`);
      }
    }
  }
  return out;
}

function sources(dir: string): Source[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sources(path);
    if (!/\.(ts|svelte|js)$/.test(name)) return [];
    return [{ path: relative(ROOT, path).split(sep).join('/'), text: readFileSync(path, 'utf8') }];
  });
}

describe('the Sync boundary (D1.11)', () => {
  const files = sources(SRC).filter((f) => f.path !== 'src/lib/sync/boundary.test.ts');

  it('src/ keeps it', () => {
    expect(files.length).toBeGreaterThan(100);
    expect(violations(files)).toEqual([]);
  });

  it('the seam is imported exactly where it belongs', () => {
    const shipped = files.filter((f) => !f.path.endsWith('.test.ts'));
    const users = shipped.filter((f) => imports(f.text).some((s) => targetOf(f.path, s) !== null && isSeam(targetOf(f.path, s)!))).map((f) => f.path);
    expect(users.sort()).toEqual([...SEAM_USERS, 'src/lib/sync/components/SyncSettings.svelte'].sort());
  });

  it('the store is imported exactly where it belongs', () => {
    const shipped = files.filter((f) => !f.path.endsWith('.test.ts'));
    const users = shipped.filter((f) => imports(f.text).some((s) => targetOf(f.path, s) !== null && isStore(targetOf(f.path, s)!))).map((f) => f.path);
    expect(users.sort()).toEqual([
      ...STORE_USERS,
      'src/lib/sync/hooks.ts',
      'src/lib/sync/components/AccountBlock.svelte',
      'src/lib/sync/components/SyncSettings.svelte',
    ].sort());
  });

  describe('mutations fail', () => {
    const plant = (path: string, text: string) => violations([...files, { path, text }]);

    it('the title bar importing the seam', () => {
      expect(plant('src/lib/components/titlebar/Titlebar.svelte', "<script>import { syncHooks } from '../../sync/hooks';</script>")).toEqual([
        'src/lib/components/titlebar/Titlebar.svelte: imports the seam ../../sync/hooks',
      ]);
    });

    it('another module importing the seam', () => {
      expect(plant('src/App.svelte', "import { syncHooks } from './lib/sync/hooks';\n")).toEqual(['src/App.svelte: imports the seam ./lib/sync/hooks']);
    });

    it('a module outside the title bar and App importing the store', () => {
      expect(plant('src/lib/stores/sneaky.ts', "import { capabilities } from '../sync/capabilities.svelte';\n")).toEqual([
        'src/lib/stores/sneaky.ts: imports the capability store ../sync/capabilities.svelte',
      ]);
    });

    it('a plain module importing the Sync page directly (it is a lazy chunk)', () => {
      expect(plant('src/lib/components/X.svelte', "<script>import S from '../sync/components/SyncSettings.svelte';</script>")).toEqual([
        'src/lib/components/X.svelte: imports ../sync/components/SyncSettings.svelte',
      ]);
    });

    it('names that merely look alike do not count', () => {
      expect(plant('src/lib/x.ts', "import type { SyncHooks } from './sync-hooks';\nimport { x } from './syncopation';\n")).toEqual([]);
    });
  });
});
