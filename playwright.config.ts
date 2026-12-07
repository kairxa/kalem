import { defineConfig, devices, type PlaywrightTestConfig } from '@playwright/test';

const PORT = Number(process.env.KALEM_E2E_PORT ?? 5174);
const baseURL = `http://127.0.0.1:${PORT}`;
const AI_PORT = Number(process.env.KALEM_E2E_AI_PORT ?? PORT + 1);
const aiBaseURL = `http://127.0.0.1:${AI_PORT}`;
const OUT = process.env.KALEM_E2E_DIST ?? (PORT === 5174 ? 'dist-e2e' : `dist-e2e-${PORT}`);
const OUT_AI = process.env.KALEM_E2E_DIST_AI ?? (PORT === 5174 ? 'dist-e2e-ai' : `dist-e2e-ai-${PORT}`);
const previewOnly = process.env.KALEM_E2E_PREVIEW_ONLY === '1';
const AI_PROJECTS = new Set(['ai', 'review-ai']);
const KNOWN_PROJECTS = new Set(['chromium', 'phone', 'tablet', 'tablet-landscape', 'review', 'ai', 'review-ai', 'perf', 'qa']);

function selectedProjects(argv: readonly string[]): string[] | null {
  const out: string[] = [];
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--project') {
      let grabbed = 0;
      while (i + 1 < argv.length && !argv[i + 1].startsWith('-')) {
        out.push(argv[++i].toLowerCase());
        grabbed++;
      }
      if (!grabbed) return null;
    } else if (arg.startsWith('--project=')) {
      out.push(arg.slice('--project='.length).toLowerCase());
    }
  }
  if (!out.length) return null;
  if (out.some((p) => p.includes('*') || !KNOWN_PROJECTS.has(p))) return null;
  return out;
}

const activeProjects = selectedProjects(process.argv);
const wantsPlainServer = !activeProjects || activeProjects.some((p) => !AI_PROJECTS.has(p));
const wantsAiServer = !activeProjects || activeProjects.some((p) => AI_PROJECTS.has(p));

const TRACE_MODES = new Set([
  'off', 'on', 'retain-on-failure', 'on-first-retry', 'on-all-retries', 'retain-on-first-failure',
]);
const VIDEO_MODES = new Set(['off', 'on', 'retain-on-failure', 'on-first-retry']);

type TraceOption = NonNullable<PlaywrightTestConfig['use']>['trace'];
type VideoOption = NonNullable<PlaywrightTestConfig['use']>['video'];

function resolveTrace(): TraceOption {
  const raw = process.env.KALEM_E2E_TRACE?.trim();
  if (!raw) return process.env.KALEM_E2E_DEBUG === '1' ? 'retain-on-failure' : 'off';
  if (raw === '1' || raw === 'true') return 'retain-on-failure';
  if (raw === 'timeline') return { mode: 'retain-on-failure', screenshots: false, snapshots: false, sources: false };
  if (TRACE_MODES.has(raw)) return raw as TraceOption;
  throw new Error(`playwright.config.ts: invalid KALEM_E2E_TRACE="${raw}"`);
}

function resolveVideo(): VideoOption {
  const raw = process.env.KALEM_E2E_VIDEO?.trim();
  if (!raw) return process.env.KALEM_E2E_DEBUG === '1' ? 'retain-on-failure' : 'off';
  if (raw === '1' || raw === 'true') return 'retain-on-failure';
  if (VIDEO_MODES.has(raw)) return raw as VideoOption;
  throw new Error(`playwright.config.ts: invalid KALEM_E2E_VIDEO="${raw}"`);
}

export function staticMockWebServers(skipBuild = previewOnly): PlaywrightTestConfig['webServer'] {
  const servers: NonNullable<PlaywrightTestConfig['webServer']> = [];
  if (wantsPlainServer) {
    servers.push({
      command: (skipBuild ? '' : `env -u KALEM_AI KALEM_E2E_DIST="${OUT}" bun x vite build --mode mock --config e2e/vite.e2e-build.config.ts && `)
        + `bun x vite preview --port ${PORT} --strictPort --outDir "${OUT}"`,
      url: baseURL,
      reuseExistingServer: false,
      timeout: 120_000,
      stdout: 'ignore',
      stderr: 'pipe',
    });
  }
  if (wantsAiServer) {
    servers.push({
      command: (skipBuild ? '' : `KALEM_AI=1 KALEM_E2E_DIST_AI="${OUT_AI}" bun x vite build --mode mock --config e2e/vite.e2e-build.config.ts && `)
        + `bun x vite preview --port ${AI_PORT} --strictPort --outDir "${OUT_AI}"`,
      url: aiBaseURL,
      reuseExistingServer: false,
      timeout: 120_000,
      stdout: 'ignore',
      stderr: 'pipe',
    });
  }
  return servers;
}

function devMockWebServers(): PlaywrightTestConfig['webServer'] {
  const servers: NonNullable<PlaywrightTestConfig['webServer']> = [];
  if (wantsPlainServer) {
    servers.push({
      command: `env -u KALEM_AI bun x vite --mode mock --config e2e/vite.e2e.config.ts --port ${PORT} --strictPort`,
      url: baseURL,
      reuseExistingServer: false,
      timeout: 60_000,
      stdout: 'ignore',
      stderr: 'pipe',
    });
  }
  if (wantsAiServer) {
    servers.push({
      command: `KALEM_AI=1 bun x vite --mode mock --config e2e/vite.e2e.config.ts --port ${AI_PORT} --strictPort`,
      url: aiBaseURL,
      reuseExistingServer: false,
      timeout: 60_000,
      stdout: 'ignore',
      stderr: 'pipe',
    });
  }
  return servers;
}

const wantsPerf = process.argv.some((arg, i, argv) =>
  arg === '--project=perf' || (arg === '--project' && argv[i + 1] === 'perf') || /(?:^|\/)perf\//.test(arg));
const useDevServer = process.env.KALEM_E2E_DEV_SERVER === '1' || wantsPerf;

export default defineConfig({
  testDir: 'e2e',
  testIgnore: ['real/**'],
  outputDir: process.env.KALEM_E2E_OUT ?? 'test-results',
  snapshotPathTemplate: '{testDir}/__screenshots__/{testFilePath}/{arg}{ext}',
  timeout: 30_000,
  expect: {
    timeout: 5_000,
    toHaveScreenshot: { maxDiffPixels: 24, threshold: 0.1, animations: 'disabled', caret: 'hide', scale: 'css' },
  },
  fullyParallel: true,
  forbidOnly: !process.env.PW_ALLOW_ONLY,
  retries: 0,
  reporter: [['list'], ['html', { open: 'never', outputFolder: process.env.KALEM_E2E_REPORT ?? 'playwright-report' }]],
  use: {
    baseURL,
    viewport: { width: 1440, height: 900 },
    colorScheme: 'dark',
    locale: 'en-US',
    timezoneId: 'Asia/Jakarta',
    trace: resolveTrace(),
    video: resolveVideo(),
    screenshot: 'only-on-failure',
    launchOptions: { ignoreDefaultArgs: ['--disable-dev-shm-usage'] },
  },
  projects: [
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } },
      testIgnore: ['real/**', 'perf/**', 'review/**', 'ai/**', 'phone/**', 'tablet/**', 'qa/**'],
    },
    {
      name: 'phone',
      testMatch: 'phone/**/*.spec.ts',
      snapshotPathTemplate: '{testDir}/__screenshots__/{projectName}/{testFilePath}/{arg}{ext}',
      use: {
        ...devices['Pixel 7'],
        viewport: { width: 412, height: 839 },
        userAgent: 'Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36',
        hasTouch: true,
        isMobile: true,
      },
    },
    {
      name: 'tablet',
      testMatch: 'tablet/**/*.spec.ts',
      snapshotPathTemplate: '{testDir}/__screenshots__/{projectName}/{testFilePath}/{arg}{ext}',
      use: {
        ...devices['Galaxy Tab S4'],
        viewport: { width: 825, height: 1318 },
        userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
        hasTouch: true,
        isMobile: true,
      },
    },
    {
      name: 'tablet-landscape',
      testMatch: 'tablet/**/*.spec.ts',
      snapshotPathTemplate: '{testDir}/__screenshots__/{projectName}/{testFilePath}/{arg}{ext}',
      use: {
        ...devices['Galaxy Tab S4'],
        viewport: { width: 1318, height: 825 },
        userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
        hasTouch: true,
        isMobile: false,
      },
    },
    {
      name: 'review',
      testMatch: 'review/**/*.spec.ts',
      use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } },
    },
    {
      name: 'ai',
      testMatch: 'ai/**/*.spec.ts',
      grepInvert: /@ai-review\b/,
      use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, baseURL: aiBaseURL },
    },
    {
      name: 'review-ai',
      testMatch: 'ai/shots.spec.ts',
      grep: /@ai-review\b/,
      use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, baseURL: aiBaseURL },
    },
    {
      name: 'perf',
      testMatch: 'perf/**/*.spec.ts',
      fullyParallel: false,
      use: {
        ...devices['Desktop Chrome'],
        viewport: { width: 1440, height: 900 },
        launchOptions: { args: ['--disable-gpu-vsync', '--disable-frame-rate-limit'], ignoreDefaultArgs: ['--disable-dev-shm-usage'] },
        video: 'off',
        trace: 'off',
      },
    },
    {
      name: 'qa',
      testMatch: 'qa/**/*.spec.ts',
      fullyParallel: false,
      use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } },
    },
  ],
  webServer: useDevServer ? devMockWebServers() : staticMockWebServers(),
});
