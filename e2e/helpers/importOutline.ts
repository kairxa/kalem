import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import type { ImportContract } from '../../src/dev/mock-import';

export { MOCK_MD_SOURCE, MOCK_SCRIV_SOURCE, assertOutline, outlineNodes } from '../../src/dev/mock-import';
export type { ImportContract } from '../../src/dev/mock-import';

export const IMPORT: ImportContract = JSON.parse(
  readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../../src-tauri/tests/fixtures/contract/import.json'), 'utf8'),
);
