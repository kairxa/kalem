import { defineConfig, type UserConfig } from 'vite';

import base from '../vite.config.ts';
import e2e from './vite.e2e.config.ts';

const e2eConfig = e2e as UserConfig;
const AI = process.env.KALEM_AI === '1';
const PORT = Number(process.env.KALEM_E2E_PORT ?? 5174);
const OUT = AI
  ? (process.env.KALEM_E2E_DIST_AI ?? (PORT === 5174 ? 'dist-e2e-ai' : `dist-e2e-ai-${PORT}`))
  : (process.env.KALEM_E2E_DIST ?? (PORT === 5174 ? 'dist-e2e' : `dist-e2e-${PORT}`));

/** @public */
export default defineConfig({
  ...e2eConfig,
  build: {
    ...(base as UserConfig).build,
    outDir: OUT,
    rolldownOptions: {
      output: {
        keepNames: true,
        codeSplitting: {
          groups: [
            { name: 'FormatBubble', test: /FormatBubble\.svelte/, includeDependenciesRecursively: false },
            {
              name: 'components/margin/margin',
              test: /components[\\/]margin[\\/]/,
              includeDependenciesRecursively: false,
            },
            { name: 'CodexCard.svelte', test: /CodexCard\.svelte/, includeDependenciesRecursively: false },
          ],
        },
      },
    },
  },
});
