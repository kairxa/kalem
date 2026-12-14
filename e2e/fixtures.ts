import { test as base, expect, type Page, type TestInfo } from '@playwright/test';

import type { MockConfig } from '../src/dev/mock-backend';
import type { IpcLogEntry } from '../src/lib/ipc/index';

interface GuardIssue {
  type: 'console.error' | 'pageerror' | 'unhandledrejection' | 'requestfailed' | 'http' | 'ipc-error' | 'error-toast';
  text: string;
}

class ConsoleGuard {
  issues: GuardIssue[] = [];
  allowed: RegExp[] = [];

  add(issue: GuardIssue): void {
    if (!this.allowed.some((re) => re.test(issue.text))) this.issues.push(issue);
  }

  allow(re: RegExp): void {
    this.allowed.push(re);
    this.issues = this.issues.filter((i) => !re.test(i.text));
  }

  clear(): void {
    this.issues = [];
  }

  summary(): string {
    return this.issues.map((i) => `  [${i.type}] ${i.text}`).join('\n');
  }
}

const IGNORED_URLS = [/\/favicon\.ico$/];

async function watch(page: Page, guard: ConsoleGuard): Promise<void> {
  page.on('console', (msg) => {
    if (msg.type() === 'error') {
      const loc = msg.location();
      guard.add({ type: 'console.error', text: `${msg.text()}${loc.url ? ` (${loc.url}:${loc.lineNumber})` : ''}` });
    }
  });
  page.on('pageerror', (err) => guard.add({ type: 'pageerror', text: err.stack ?? String(err) }));
  page.on('requestfailed', (req) => {
    if (req.failure()?.errorText === 'net::ERR_ABORTED') return;
    if (IGNORED_URLS.some((re) => re.test(req.url()))) return;
    guard.add({ type: 'requestfailed', text: `${req.method()} ${req.url()}: ${req.failure()?.errorText}` });
  });
  page.on('response', (res) => {
    if (res.status() >= 400 && !IGNORED_URLS.some((re) => re.test(res.url()))) {
      guard.add({ type: 'http', text: `${res.status()} ${res.request().method()} ${res.url()}` });
    }
  });
  await page.exposeBinding('__kalemReportRejection', (_src, text: string) =>
    guard.add({ type: 'unhandledrejection', text }),
  );
  await page.addInitScript(() => {
    window.addEventListener('unhandledrejection', (e) => {
      const r = e.reason as { stack?: string; message?: string } | undefined;
      const text = r?.stack ?? r?.message ?? JSON.stringify(e.reason);
      (window as unknown as { __kalemReportRejection?: (t: string) => void }).__kalemReportRejection?.(text);
    });
  });
}

export async function readIpcLog(page: Page): Promise<IpcLogEntry[]> {
  if (page.isClosed()) return [];
  return page.evaluate(() => window.__kalemIpcLog ?? []).catch(() => []);
}

const TAIL = 15;

function formatEntry(e: IpcLogEntry): string {
  const out = e.error !== undefined ? `✗ ${JSON.stringify(e.error)}` : `→ ${JSON.stringify(e.result) ?? 'undefined'}`;
  const args = e.args === undefined ? '' : JSON.stringify(e.args);
  const clip = (s: string) => (s.length > 160 ? s.slice(0, 157) + '…' : s);
  return `  ${e.type === 'event' ? '⚡' : '·'} ${e.cmd}(${clip(args)}) ${clip(out)} ${e.ms.toFixed(1)}ms`;
}

async function attachIpcLog(page: Page, testInfo: TestInfo): Promise<void> {
  const log = await readIpcLog(page);
  await testInfo.attach('ipc-log.json', { body: JSON.stringify(log, null, 2), contentType: 'application/json' });
  if (testInfo.expectedStatus !== 'passed') return;
  const tail = log.slice(-TAIL).map(formatEntry).join('\n');
  console.log(`\n── IPC log tail (${Math.min(TAIL, log.length)} of ${log.length}) for "${testInfo.title}" ──\n${tail || '  (empty)'}\n`);
}

const MOTION_KEEP = '.cm-cursorLayer, .opening .bar.moving span, .pulse';

function motionOff(keep: string): void {
  window.__kalemMotion = 'off';
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(
    `*, *::before, *::after { transition-duration: 0s !important; transition-delay: 0s !important; scroll-behavior: auto !important; }\n` +
      `:not(${keep}), :not(${keep})::before, :not(${keep})::after { animation-duration: 0s !important; animation-delay: 0s !important; }`,
  );
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  const animate = Element.prototype.animate;
  Element.prototype.animate = function (this: Element, keyframes: Keyframe[] | PropertyIndexedKeyframes | null, options?: number | KeyframeAnimationOptions): Animation {
    const o: KeyframeAnimationOptions = typeof options === 'number' ? { duration: options } : { ...(options ?? {}) };
    if (o.iterations === Infinity) return animate.call(this, keyframes, o);
    const a = animate.call(this, keyframes, Object.assign(o, { duration: 0, delay: 0, endDelay: 0 }));
    queueMicrotask(() => {
      if (a.playState === 'idle' || a.playbackRate === 0) return;
      if (a.playState !== 'finished') a.finish();
      const done = a.onfinish;
      if (!done) return;
      a.onfinish = null;
      done.call(a, new AnimationPlaybackEvent('finish', { currentTime: a.currentTime, timelineTime: document.timeline.currentTime }));
    });
    return a;
  };
}

declare global {
  interface Window {
    __kalemMotion?: 'off';
  }
}

interface Fixtures {
  mockConfig: MockConfig;
  guard: ConsoleGuard;
  motion: 'by-tag' | 'on' | 'off';
}

export const test = base.extend<Fixtures>({
  mockConfig: [{}, { option: true }],
  motion: ['by-tag', { option: true }],

  guard: async ({}, use) => {
    await use(new ConsoleGuard());
  },

  page: async ({ page, guard, mockConfig, motion }, use, testInfo) => {
    await watch(page, guard);
    if (motion === 'off' || (motion === 'by-tag' && !testInfo.tags.includes('@motion'))) await page.addInitScript(motionOff, MOTION_KEEP);
    await page.addInitScript((cfg) => {
      window.__kalemMockConfig = cfg;
    }, mockConfig);

    await use(page);

    const rejected = page.isClosed() ? [] : await page.evaluate(() => (window.__kalemIpcLog ?? []).filter((e) => e.type === 'invoke' && e.error !== undefined)).catch(() => []);
    for (const e of rejected) guard.add({ type: 'ipc-error', text: `${e.cmd} rejected: ${JSON.stringify(e.error)}` });
    if (!page.isClosed()) {
      const toasts = await page
        .locator('[data-testid="toast"][data-kind="error"]')
        .evaluateAll((els) =>
          els.map((el) => {
            const text = (el as HTMLElement).innerText;
            const raw = el.getAttribute('data-raw-error');
            return raw && !text.includes(raw) ? `${text} [${raw}]` : text;
          }),
        )
        .catch(() => []);
      for (const text of toasts) guard.add({ type: 'error-toast', text });
    }

    const failed = testInfo.status !== testInfo.expectedStatus;
    if (failed || guard.issues.length) await attachIpcLog(page, testInfo);
    if (guard.issues.length) {
      await testInfo.attach('console-guard.txt', { body: guard.summary(), contentType: 'text/plain' });
      throw new Error(`console guard: ${guard.issues.length} issue(s)\n${guard.summary()}`);
    }
  },
});

export { expect };
