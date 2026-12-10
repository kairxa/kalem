import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';

function resolveSiblingSanitizer(): string | null {
  const candidates: string[] = [];
  if (process.env.KALEM_PUBLISH_DIR) {
    candidates.push(resolve(process.env.KALEM_PUBLISH_DIR, 'contract/sanitizer.ts'));
  }
  candidates.push(resolve(process.cwd(), '../kalem-publish/contract/sanitizer.ts'));
  const commonDir = spawnSync('git', ['rev-parse', '--git-common-dir'], {
    cwd: process.cwd(),
    encoding: 'utf8',
  });
  if (commonDir.status === 0 && commonDir.stdout.trim()) {
    const repoRoot = dirname(resolve(process.cwd(), commonDir.stdout.trim()));
    candidates.push(resolve(repoRoot, '../kalem-publish/contract/sanitizer.ts'));
  }
  return candidates.find((p) => existsSync(p)) ?? null;
}

const sanitizerPath = resolveSiblingSanitizer();

if (!sanitizerPath) {
  console.error('Could not locate sibling kalem-publish/contract/sanitizer.ts');
  process.exit(1);
}

const sanitizerMod = await import(sanitizerPath);
const validateCanonicalHtml = sanitizerMod.validateCanonicalHtml as (
  input: string | Uint8Array,
) => { ok: true; hasImages: boolean; assetHashes: string[] } | { ok: false; error: string; reason: string };

const tmpDir = mkdtempSync(join(tmpdir(), 'kalem-publish-corpus-'));
const corpusPath = join(tmpDir, 'corpus.jsonl');

try {
  const cargo = spawnSync(
    'cargo',
    [
      'test',
      '-p',
      'kalem',
      '--features',
      'publish',
      '--lib',
      'core::export::publish_html::tests::emit_parse5_conformance_corpus',
      '--',
      '--ignored',
      '--exact',
    ],
    {
      cwd: resolve(process.cwd(), 'src-tauri'),
      env: { ...process.env, KALEM_PUBLISH_CORPUS_OUT: corpusPath },
      stdio: 'inherit',
    },
  );
  if (cargo.status !== 0) {
    process.exit(cargo.status ?? 1);
  }

  const lines = readFileSync(corpusPath, 'utf8')
    .split('\n')
    .filter((l) => l.trim().length > 0);
  if (lines.length < 501) {
    console.error(`Expected at least 501 conformance documents, got ${lines.length}`);
    process.exit(1);
  }

  let failed = 0;
  for (const line of lines) {
    const row = JSON.parse(line) as { name: string; html: string };
    const bytes = new TextEncoder().encode(row.html);
    const res = validateCanonicalHtml(bytes);
    if (!res.ok) {
      failed += 1;
      console.error(`FAIL ${row.name}: ${res.error}: ${res.reason}`);
      if (failed >= 5) break;
    }
  }

  if (failed > 0) {
    process.exit(1);
  }
  console.log(`ok  parse5 canonical HTML5 conformance passed (${lines.length} documents)`);
} finally {
  rmSync(tmpDir, { recursive: true, force: true });
}
