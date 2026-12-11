import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { describe, expect, it } from 'vitest';

const SCRIPT = 'scripts/check-complexity-ratchet.py';

function run(args: string[]) {
  return spawnSync('python3', [SCRIPT, ...args], { encoding: 'utf8' });
}

function makeFixture() {
  const dir = mkdtempSync(join(tmpdir(), 'kalem-complexity-fixture-'));
  const root = join(dir, 'repo');
  mkdirSync(join(root, 'src'), { recursive: true });
  for (const rel of ['src-tauri/src/core', 'crates/kalem-core/src', 'crates/kalem-ai/src', 'crates/kalem-net/src', 'crates/kalem-publish/src']) {
    mkdirSync(join(root, rel), { recursive: true });
  }
  const oxlintPath = join(dir, 'oxlint.json');
  const ratchetPath = join(dir, 'ratchet.json');
  const writeRepoFile = (rel: string, content: string) => {
    const full = join(root, rel);
    mkdirSync(dirname(full), { recursive: true });
    writeFileSync(full, content);
  };
  const writeOxlint = (payload: unknown) => writeFileSync(oxlintPath, JSON.stringify(payload));
  const writeRatchet = (payload: unknown) => writeFileSync(ratchetPath, JSON.stringify(payload));
  const check = (...extra: string[]) =>
    run(['--root', root, '--oxlint-json', oxlintPath, '--ratchet', ratchetPath, ...extra]);
  const cleanup = () => rmSync(dir, { recursive: true, force: true });
  return { root, oxlintPath, ratchetPath, writeRepoFile, writeOxlint, writeRatchet, check, cleanup };
}

describe('check-complexity-ratchet.py', () => {
  it('passes against the recorded repository baseline and prints hotspots', () => {
    const ok = run([]);
    expect(ok.status, ok.stderr || ok.stdout).toBe(0);
    expect(ok.stdout).toContain('ok   complexity ratchet');

    const rep = run(['--report']);
    expect(rep.status, rep.stderr || rep.stdout).toBe(0);
    expect(rep.stdout).toContain('Top simplification hotspots:');
  });

  it('rejects oxlint regressions, stale ceilings, zero-ceiling violations, and normalizes backslashes', () => {
    const fx = makeFixture();
    try {
      fx.writeOxlint({
        number_of_files: 5,
        diagnostics: [
          { filename: 'src\\lib\\foo.ts', code: 'eslint(complexity)', message: 'too complex' },
          { filename: './src/lib/foo.ts', code: 'eslint(complexity)', message: 'too complex' },
        ],
      });
      fx.writeRatchet({
        oxlint: { 'src/lib/foo.ts': { 'eslint(complexity)': 2 } },
        file_lines: {},
      });
      expect(fx.check().status).toBe(0);

      fx.writeRatchet({
        oxlint: { 'src/lib/foo.ts': { 'eslint(complexity)': 1 } },
        file_lines: {},
      });
      const reg = fx.check();
      expect(reg.status).toBe(1);
      expect(reg.stderr).toContain('regression(s) above recorded ceiling');
      expect(reg.stderr).toContain('src/lib/foo.ts [eslint(complexity)]: 2 > ceiling 1');

      fx.writeRatchet({
        oxlint: { 'src/lib/foo.ts': { 'eslint(complexity)': 3 } },
        file_lines: {},
      });
      const stale = fx.check();
      expect(stale.status).toBe(1);
      expect(stale.stderr).toContain('stale ceiling(s)');

      fx.writeOxlint({
        number_of_files: 5,
        diagnostics: [
          { filename: 'src/lib/foo.ts', code: 'typescript(no-explicit-any)', message: 'no any' },
        ],
      });
      const zero = fx.check();
      expect(zero.status).toBe(1);
      expect(zero.stderr).toContain('zero-ceiling rule violation(s)');
      expect(zero.stderr).toContain('typescript(no-explicit-any)');
    } finally {
      fx.cleanup();
    }
  });

  it('rejects empty, boolean-typed, or malformed oxlint JSON and preserves baseline on failed --update', () => {
    const fx = makeFixture();
    try {
      fx.writeRatchet({ oxlint: { 'src/a.ts': { 'eslint(complexity)': 1 } }, file_lines: {} });
      const before = readFileSync(fx.ratchetPath, 'utf8');

      fx.writeOxlint({});
      expect(fx.check().status).toBe(2);

      fx.writeOxlint({ diagnostics: [], number_of_files: true });
      expect(fx.check().status).toBe(2);
      expect(fx.check('--update').status).toBe(2);
      expect(readFileSync(fx.ratchetPath, 'utf8')).toBe(before);

      fx.writeOxlint({
        number_of_files: 3,
        diagnostics: [{ filename: 'src/bad.ts', code: null, message: 'Unexpected token' }],
      });
      const bad = fx.check();
      expect(bad.status).toBe(1);
      expect(bad.stderr).toContain('unrecognized or parser diagnostic(s)');
    } finally {
      fx.cleanup();
    }
  });

  it('tracks file_lines regressions/stale ceilings and counts Rust production code after #[cfg(test)] imports', () => {
    const fx = makeFixture();
    try {
      fx.writeOxlint({ number_of_files: 1, diagnostics: [] });
      const bigCss = Array.from({ length: 605 }, (_, i) => `.c${i} { color: red; }`).join('\n') + '\n';
      fx.writeRepoFile('src/styles.css', bigCss);

      const rustLines = [
        '#[cfg(test)]',
        'use crate::{',
        '  Alpha,',
        '  Beta,',
        '};',
        '#[cfg(test)]',
        'fn check(bytes: [u8; 32]) {',
        ...Array.from({ length: 50 }, (_, i) => `  let _x${i} = bytes[0];`),
        '}',
        '#[cfg(test)]',
        'mod inline_tests {',
        ...Array.from({ length: 300 }, (_, i) => `  fn t${i}() { let _ = "{"; }`),
        '}',
        '#[cfg(test)]',
        'const extern "C" fn abi_check() {}',
        ...Array.from({ length: 1005 }, (_, i) => `pub fn prod_${i}() -> usize { ${i} }`),
      ].join('\n');
      fx.writeRepoFile('src-tauri/src/core/big.rs', rustLines);

      fx.writeRatchet({
        oxlint: {},
        file_lines: { 'src/styles.css': 605, 'src-tauri/src/core/big.rs': 1005 },
      });
      expect(fx.check().status).toBe(0);

      fx.writeRatchet({
        oxlint: {},
        file_lines: { 'src/styles.css': 604, 'src-tauri/src/core/big.rs': 1005 },
      });
      const reg = fx.check();
      expect(reg.status).toBe(1);
      expect(reg.stderr).toContain('src/styles.css [file_lines]: 605 > ceiling 604');

      fx.writeRatchet({
        oxlint: {},
        file_lines: { 'src/styles.css': 610, 'src-tauri/src/core/big.rs': 1005 },
      });
      const stale = fx.check();
      expect(stale.status).toBe(1);
      expect(stale.stderr).toContain('src/styles.css [file_lines]: 605 < ceiling 610');
    } finally {
      fx.cleanup();
    }
  });

  it('refuses --update on ceiling increases while preserving the baseline, and allows lowering with external paths', () => {
    const fx = makeFixture();
    try {
      const initial = {
        oxlint: { 'src/lib/a.ts': { 'eslint(complexity)': 2 } },
        file_lines: {},
      };
      fx.writeRatchet(initial);
      const beforeText = readFileSync(fx.ratchetPath, 'utf8');

      fx.writeOxlint({
        number_of_files: 2,
        diagnostics: [
          { filename: 'src/lib/a.ts', code: 'eslint(complexity)', message: '1' },
          { filename: 'src/lib/a.ts', code: 'eslint(complexity)', message: '2' },
          { filename: 'src/lib/a.ts', code: 'eslint(complexity)', message: '3' },
        ],
      });
      const refused = fx.check('--update');
      expect(refused.status).toBe(1);
      expect(refused.stderr).toContain('refusing --update');
      expect(readFileSync(fx.ratchetPath, 'utf8')).toBe(beforeText);

      fx.writeOxlint({
        number_of_files: 2,
        diagnostics: [{ filename: 'src/lib/a.ts', code: 'eslint(complexity)', message: '1' }],
      });
      const lowered = fx.check('--update');
      expect(lowered.status, lowered.stderr).toBe(0);
      const updated = JSON.parse(readFileSync(fx.ratchetPath, 'utf8')) as {
        oxlint: Record<string, Record<string, number>>;
      };
      expect(updated.oxlint['src/lib/a.ts']['eslint(complexity)']).toBe(1);
    } finally {
      fx.cleanup();
    }
  });

  it('fails closed when a configured Rust source root is missing', () => {
    const fx = makeFixture();
    try {
      fx.writeOxlint({ number_of_files: 1, diagnostics: [] });
      fx.writeRatchet({ oxlint: {}, file_lines: {} });
      rmSync(join(fx.root, 'crates/kalem-ai/src'), { recursive: true, force: true });
      const res = fx.check();
      expect(res.status).toBe(1);
      expect(res.stderr).toContain('missing Rust root directory crates/kalem-ai/src');
    } finally {
      fx.cleanup();
    }
  });
});
