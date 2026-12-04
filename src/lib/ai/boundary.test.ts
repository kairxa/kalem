import { readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { describe, expect, it } from 'vitest';

const ROOT = resolve(__dirname, '../../..');
const SRC = join(ROOT, 'src');

interface Source {
  path: string;
  text: string;
}

const SEAMS = new Set(['$kalem-ai', '$kalem-ai-mock']);
const SEAM_USERS = new Set(['src/main.ts', 'src/lib/components/settings/SettingsSheet.svelte', 'src/dev/mock-ipc.ts']);

function imports(text: string): { spec: string; typeOnly: boolean }[] {
  const out: { spec: string; typeOnly: boolean }[] = [];
  const re = /\b(import|export)\s+(type\s+)?(?:[^'"`;]*?\sfrom\s+)?['"]([^'"]+)['"]|\bimport\(\s*['"]([^'"]+)['"]\s*\)/g;
  for (const m of text.matchAll(re)) {
    if (m[4]) out.push({ spec: m[4], typeOnly: false });
    else out.push({ spec: m[3], typeOnly: !!m[2] });
  }
  return out;
}

function isAi(target: string): boolean {
  if (target.startsWith('src/lib/ai/')) return true;
  const types = target.match(/^src\/lib\/ipc\/types\/([^/]+?)(\.ts)?$/);
  return !!types && (/^ai-/.test(types[1]) || /^Ai[A-Z]/.test(types[1]) || types[1] === 'SceneMemory');
}

function violations(files: Source[]): string[] {
  const out: string[] = [];
  for (const f of files) {
    if (f.path.startsWith('src/lib/ipc/types/')) continue;
    const insideAi = f.path.startsWith('src/lib/ai/') || /^src\/dev\/mock-ai[^/]*\.ts$/.test(f.path);
    for (const { spec, typeOnly } of imports(f.text)) {
      const bare = spec.replace(/\?.*$/, '');
      if (SEAMS.has(bare)) {
        if (!SEAM_USERS.has(f.path)) out.push(`${f.path}: imports the seam ${bare}`);
        continue;
      }
      if (!bare.startsWith('.')) continue;
      const target = relative(ROOT, resolve(ROOT, dirname(f.path), bare)).split(sep).join('/');
      if (!isAi(target) || insideAi) continue;
      if (f.path === 'src/lib/ipc/index.ts' && typeOnly) continue;
      out.push(`${f.path}: imports ${spec}`);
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

const NEUTRAL = ['src/lib/editor/extensions.ts'];
const aiTokens = (text: string): string[] => [...text.matchAll(/(?<![A-Za-z0-9])ai(?![a-z0-9])|(?<![A-Za-z])AI(?![A-Za-z])|(?<![a-z])Ai(?=[A-Z])/g)].map((m) => m[0]);

describe('the AI boundary (DoD M9a #2)', () => {
  const files = sources(SRC).filter((f) => f.path !== 'src/lib/ai/boundary.test.ts');

  it('src/ keeps it', () => {
    expect(files.length).toBeGreaterThan(100);
    expect(violations(files)).toEqual([]);
  });

  it('the seams are imported exactly where they belong', () => {
    const users = files.filter((f) => imports(f.text).some((i) => SEAMS.has(i.spec))).map((f) => f.path);
    expect(users.sort()).toEqual([...SEAM_USERS].sort());
  });

  it('M9b #2: the extension points hold no `ai` token (and a planted one is found)', () => {
    for (const path of NEUTRAL) {
      const f = files.find((x) => x.path === path)!;
      expect(f, path).toBeTruthy();
      expect(aiTokens(f.text), path).toEqual([]);
    }
    expect(aiTokens("registerNoteTag('ai', x)")).toEqual(['ai']);
    expect(aiTokens('// the AI flavour')).toEqual(['AI']);
    expect(aiTokens('type AiTask = 1')).toEqual(['Ai']);
    expect(aiTokens('const said = again; // available, contains, chair')).toEqual([]);
  });

  it('ipc/index.ts imports the AI command names as a type only', () => {
    const index = files.find((f) => f.path === 'src/lib/ipc/index.ts')!;
    const ai = imports(index.text).filter((i) => /ai-/.test(i.spec));
    expect(ai.length).toBeGreaterThan(0);
    expect(ai.every((i) => i.typeOnly)).toBe(true);
  });

  describe('mutations fail', () => {
    const plant = (path: string, text: string) => violations([...files, { path, text }]);

    it('a plain module importing lib/ai/ipc.ts', () => {
      expect(plant('src/lib/stores/sneaky.ts', "import { aiIpc } from '../ai/ipc';\n")).toEqual(['src/lib/stores/sneaky.ts: imports ../ai/ipc']);
    });

    it('a plain component importing an AI type, even type-only', () => {
      expect(plant('src/lib/components/X.svelte', "<script lang=\"ts\">import type { AiOverview } from '../ipc/types/AiOverview';</script>")).toHaveLength(1);
      expect(plant('src/lib/x.ts', "export type { SceneMemory } from './ipc/types/SceneMemory';")).toHaveLength(1);
      expect(plant('src/lib/x.ts', "import { AI_MEMORY_PROGRESS } from './ipc/types/ai-events';")).toHaveLength(1);
    });

    it('a lazy import of an AI component', () => {
      expect(plant('src/App.svelte', "const m = import('./lib/ai/components/AiSettings.svelte');")).toHaveLength(1);
    });

    it('ipc/index.ts importing AI code as a value', () => {
      const index = files.find((f) => f.path === 'src/lib/ipc/index.ts')!;
      const mutated = { ...index, text: `${index.text}\nimport { AI_COMMANDS } from './types/ai-commands';\n` };
      expect(violations([...files.filter((f) => f !== index), mutated])).toEqual(["src/lib/ipc/index.ts: imports ./types/ai-commands"]);
    });

    it('another module importing a seam', () => {
      expect(plant('src/lib/components/Other.svelte', "<script>import { aiHooks } from '$kalem-ai';</script>")).toEqual(['src/lib/components/Other.svelte: imports the seam $kalem-ai']);
    });

    it('M9b #2: Write.svelte importing the seam', () => {
      expect(plant('src/views/Write.svelte', "<script lang=\"ts\">import { aiHooks } from '$kalem-ai';</script>")).toEqual(['src/views/Write.svelte: imports the seam $kalem-ai']);
    });

    it('names that merely look alike do not count', () => {
      expect(plant('src/lib/x.ts', "import { a } from './ai-hooks';\nimport { b } from './ai-off/hooks';\nimport { c } from './ipc/types/Aisle';")).toEqual([]);
    });
  });
});
