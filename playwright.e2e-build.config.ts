import { readFileSync } from 'node:fs';
import { defineConfig } from '@playwright/test';

import base, { staticMockWebServers } from './playwright.config';

const phase = process.env.KALEM_E2E_PHASE_PATTERN;
const hasTraceOverride = Boolean(process.env.KALEM_E2E_TRACE?.trim() || process.env.KALEM_E2E_DEBUG === '1');

/** @public */
export default defineConfig({
  ...base,
  ...(phase ? { grep: new RegExp(readFileSync(phase, 'utf8')) } : {}),
  use: {
    ...base.use,
    ...(hasTraceOverride
      ? {}
      : { trace: { mode: 'retain-on-failure', screenshots: false, snapshots: false, sources: false } }),
  },
  webServer: staticMockWebServers(),
});
