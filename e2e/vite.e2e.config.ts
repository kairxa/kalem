import { defineConfig, type Plugin, type UserConfig } from 'vite';

import base from '../vite.config.ts';

const MUTANTS: Record<string, { file: string; edit: (code: string) => string }> = {
  'static-pdfjs': { file: 'src/views/Write.svelte', edit: (code) => `import 'pdfjs-dist';\n${code}` },
  'spine-no-research': { file: 'src/lib/actions/contentsSection.ts', edit: (code) => replaceAll(code, /\[\s*['"]research['"]\s*,\s*['"]contents-research['"]\s*\]\s*,?/, '') },
  'clip-cancel-noop': { file: 'src/lib/stores/research.svelte.ts', edit: (code) => replaceAll(code, /ipc\.webClipCancel\([^)]*\)/g, 'Promise.resolve(null)') },
  'ai-key-echo': { file: 'src/lib/ai/components/AiSettings.svelte', edit: (code) => replaceAll(code, /input\.value\s*=\s*(?:''|"");/, 'document.documentElement.dataset.lastKey = input.value;') },
  'ai-failure-generic': { file: 'src/lib/ai/format.ts', edit: (code) => replaceAll(code, /ta\(`ai\.failure\.\$\{kind\}`[^)]*\)/, "ta('ai.failure.network')") },
  'ai-consent-bypass': { file: 'src/lib/ai/components/MemorySheet.svelte', edit: (code) => replaceAll(code, /(\$\.get\(shown\)|shown)\.consent_needed/, '($1.consent_needed && false)') },
  'ai-progress-stuck': { file: 'src/lib/ai/store.svelte.ts', edit: (code) => replaceAll(code, /if\s*\((?:\$\.strict_equals\(p\.job,\s*job\)|p\.job\s*===\s*job)\s*&&\s*(?:\$\.strict_equals\(this\.build\?\.job,\s*job\)|this\.build\?\.job\s*===\s*job)\)/, 'if (false)') },
  'ai-fresh-no-reset': { file: 'src/lib/ai/keepFresh.ts', edit: (code) => replaceAll(code, /if\s*\(this\.#timer\s*!==\s*null\)\s*this\.#arm\(\);/, 'void 0;') },
};

function replaceAll(code: string, re: RegExp, to: string): string {
  if (!re.test(code)) throw new Error(`the mutant no longer matches the source: ${re}`);
  return code.replace(re, to);
}

function mutant(name: string | undefined): Plugin[] {
  if (!name) return [];
  const m = MUTANTS[name];
  if (!m) throw new Error(`unknown KALEM_MUTATE ${name}: ${Object.keys(MUTANTS).join(', ')}`);
  return [
    {
      name: `kalem-mutant-${name}`,
      enforce: 'post',
      transform(code, id) {
        if (id.split('?')[0].endsWith(m.file) && !/[?&]type=style/.test(id)) return { code: m.edit(code), map: null };
      },
    },
  ];
}

export default defineConfig({
  ...(base as UserConfig),
  plugins: [...((base as UserConfig).plugins ?? []), ...mutant(process.env.KALEM_MUTATE)],
  server: { ...(base as UserConfig).server, hmr: false, watch: null },
  cacheDir: process.env.KALEM_AI === '1' ? 'node_modules/.vite-ai' : 'node_modules/.vite',
});
