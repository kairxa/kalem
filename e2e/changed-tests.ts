import { execFileSync } from 'node:child_process';

const git = (...args: string[]) => execFileSync('git', args, { encoding: 'utf8', maxBuffer: 64 << 20 });

function changedLines(base: string): Map<string, Set<number> | null> {
  const out = new Map<string, Set<number> | null>();
  let lines: Set<number> | null | undefined;
  for (const line of git('diff', '-U0', '--no-color', '--no-ext-diff', '--no-renames', base, '--', 'e2e').split('\n')) {
    if (line.startsWith('+++ ')) {
      const m = line.match(/^\+\+\+ b\/e2e\/(.+\.spec\.ts)$/);
      lines = m ? new Set<number>() : undefined;
      if (m) out.set(m[1], lines!);
      continue;
    }
    const h = lines && line.match(/^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/);
    if (h) {
      const start = Number(h[1]);
      const n = h[2] === undefined ? 1 : Number(h[2]);
      for (let i = 0; i < Math.max(n, 1); i++) lines!.add(start + i);
    }
  }
  for (const f of git('ls-files', '--others', '--exclude-standard', '-z', '--', 'e2e').split('\0')) {
    const m = f.match(/^e2e\/(.+\.spec\.ts)$/);
    if (m) out.set(m[1], null);
  }
  return out;
}

interface Spec {
  file: string;
  line: number;
  title: string;
}

export function changedTests<T extends Spec>(base: string, tests: T[]): T[] {
  const changed = changedLines(base);
  const picked: T[] = [];
  for (const [file, lines] of changed) {
    const mine = tests.filter((t) => t.file === file);
    const starts = [...new Set(mine.map((t) => t.line))].sort((a, b) => a - b);
    for (const t of mine) {
      const end = (starts.find((s) => s > t.line) ?? Infinity) - 1;
      if (lines === null || [...lines].some((l) => l >= t.line && l <= end)) picked.push(t);
    }
  }
  return picked;
}
