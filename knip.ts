import type { KnipConfig } from 'knip';

const config: KnipConfig = {
  entry: [
    'scripts/*.ts!',
    'scripts/vitest.config.ts',
    'playwright.e2e-build.config.ts',
    'e2e/vite.e2e-build.config.ts',
    'e2e/burn-in.ts',
    'e2e/gate.ts',
    'e2e/gate-reporter.ts',
    'e2e/real/*.mjs',
    'src/dev/mock-ai-off.ts',
    'tools/names/build.ts',
    'tools/packs/build.ts',
    'tools/packs/upload.ts',
  ],
  vitest: { config: ['vite.config.ts', 'scripts/vitest.config.ts'] },
  includeEntryExports: true,
  project: ['src/**/*.{ts,svelte,css}', 'e2e/**/*.ts', 'scripts/**/*.ts', 'tools/**/*.ts', '*.ts'],
  compilers: {
    css: (text: string) =>
      [...text.matchAll(/@import\s+(?:url\()?['"]([^'"]+)['"]|url\(\s*['"]?(@[\w.-]+\/[\w.-]+[^'")\s]*)['"]?\s*\)/g)]
        .map(([, imp, pkg]) => `import '${imp ?? pkg}';`)
        .join('\n'),
  },
  ignore: ['src/lib/ipc/types/**'],
  ignoreBinaries: ['wslpath', 'dpkg-deb', 'bsdtar', 'findmnt', 'rclone', 'cmdkey', 'cmdkey.exe', 'taskkill.exe', 'ffmpeg'],
  ignoreUnresolved: [/^scripts\/[\w-]+\.ts$/],
};

export default config;
