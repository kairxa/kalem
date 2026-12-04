import { it, type TestFunction } from 'vitest';

export function timing(name: string, fn: TestFunction, timeout?: number): void {
  const run = process.env.KALEM_TIMING === '1' ? it : it.skip;
  run(`timing: ${name}`, fn, timeout);
}
