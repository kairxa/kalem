import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const FROZEN: Record<string, string> = {
  'layout.ts': '580c10c596ba7332ec0d1237bd754732310431ace5272b915c3bda1136a8e3eb',
  'MarginNotes.svelte': '6d6668a9518da5381c30dfe6848193f0a80f173028ade1d434f5b7cc719e98c4',
};

describe('the margin-notes layer is unchanged by new note types (M6a #9)', () => {
  for (const [file, sha] of Object.entries(FROZEN)) {
    it(`${file} keeps its bytes`, () => {
      const bytes = readFileSync(resolve(__dirname, file));
      expect(createHash('sha256').update(bytes).digest('hex')).toBe(sha);
    });
  }
});
