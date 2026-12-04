import { readdirSync, readFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import ts from 'typescript';
import { expect, it } from 'vitest';

function switchesWithoutGuard(source: string, path: string): string[] {
  const script = path.endsWith('.svelte') ? [...source.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/g)].map((match) => match[1]).join('\n') : source;
  const file = ts.createSourceFile(path + '.ts', script, ts.ScriptTarget.Latest, true);
  const unguarded: string[] = [];
  function visit(node: ts.Node): void {
    if (ts.isSwitchStatement(node)) {
      const guard = node.caseBlock.clauses.at(-1);
      if (!guard || !ts.isDefaultClause(guard) ||
        !guard.statements.some((statement) => /\bassertNever\(|\bconst\s+\w+\s*:\s*never\s*=/.test(statement.getText(file)))) {
        unguarded.push(node.expression.getText(file));
      }
    }
    ts.forEachChild(node, visit);
  }
  visit(file);
  return unguarded;
}

it('requires a never guard on Sync switches, including inside Svelte scripts', () => {
  const root = resolve(__dirname, '../../..');
  const syncDir = join(root, 'src/lib/sync');
  const files = readdirSync(syncDir, { recursive: true, encoding: 'utf8' }).filter((f) => /(?<!\.test)\.(ts|svelte)$/.test(f))
    .map((f) => join(syncDir, f));
  files.push(join(root, 'src/dev/mock-sync.ts'));
  expect(files).toContain(join(syncDir, 'components/Books.svelte'));
  const failures = files.flatMap((path) =>
    switchesWithoutGuard(readFileSync(path, 'utf8'), path).map((value) => `${relative(root, path)}: ${value}`));
  expect(failures).toEqual([]);
});

it('rejects a new switch arm hidden behind a fallback', () => {
  const planted = "switch (reply.kind) { case 'listed': break; default: break; }";
  expect(switchesWithoutGuard(planted, 'book.ts')).toEqual(['reply.kind']);
  expect(switchesWithoutGuard(planted.replace('default: break', 'default: assertNever(reply)'), 'book.ts')).toEqual([]);
});
