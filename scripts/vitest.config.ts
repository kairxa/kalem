import { defineConfig } from 'vitest/config';

/** @public */
export default defineConfig({
  test: { include: ['scripts/**/*.test.ts'], environment: 'node', testTimeout: 30_000 },
});
