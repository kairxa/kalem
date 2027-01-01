import type { TestInfo } from '@playwright/test';

import { test } from '../fixtures';
import { installPersistentIpcErrorRecorder, parseEnvInt } from './monkey-core';
import { runDesktopV020Monkey } from './v020-desktop-monkey';
import { runPhoneV020Monkey } from './v020-phone-monkey';

async function attachRun(
  testInfo: TestInfo,
  name: string,
  run: () => Promise<{ report: string; summary: string }>,
): Promise<void> {
  let body = '';
  try {
    const result = await run();
    body = result.report;
    console.log(result.summary);
  } catch (error) {
    body = error instanceof Error ? error.message : String(error);
    throw error;
  } finally {
    if (body) {
      await testInfo.attach(name, { body, contentType: 'text/plain' });
    }
  }
}

test.describe('Desktop 0.2.0 surfaces & dock-handoff monkey', () => {
  test.use({
    mockConfig: {
      capabilities: { sync: true },
      sync: { account: 'trial', book: 'synced' },
    },
  });

  test('fuzzes Keep Beside, Lenses, Find, Online History, Editorial, Book Studio, Cuttings, Flow, Furigana & Series', async ({ page, guard }, testInfo: TestInfo) => {
    const seed = parseEnvInt('KALEM_MONKEY_SEED', 2020, 0);
    const globalSteps = parseEnvInt('KALEM_MONKEY_STEPS', 40, 1);
    const steps = parseEnvInt('KALEM_V020_DESKTOP_STEPS', globalSteps, 1);
    test.setTimeout(Math.max(180_000, steps * 4_000));
    await installPersistentIpcErrorRecorder(page);
    await attachRun(testInfo, 'monkey-replay-desktop-v020.txt', () =>
      runDesktopV020Monkey(page, guard, seed, steps),
    );
  });
});

test.describe('Android Phone 0.2.0 surfaces & Back-unwind monkey', () => {
  test.use({
    viewport: { width: 412, height: 839 },
    userAgent: 'Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36',
    hasTouch: true,
    isMobile: true,
    mockConfig: {
      capabilities: { sync: true },
      sync: { account: 'trial', book: 'synced' },
    },
  });

  test('fuzzes phone Furigana, Cuttings sheet, Chapter Flow, Web Copy, Split, Series Codex & Online History with Back unwind', async ({ page, guard }, testInfo: TestInfo) => {
    const seed = parseEnvInt('KALEM_MONKEY_SEED', 2020, 0);
    const globalSteps = parseEnvInt('KALEM_MONKEY_STEPS', 32, 1);
    const steps = parseEnvInt('KALEM_V020_PHONE_STEPS', globalSteps, 1);
    test.setTimeout(Math.max(180_000, steps * 4_000));
    await installPersistentIpcErrorRecorder(page);
    await attachRun(testInfo, 'monkey-replay-phone-v020.txt', () =>
      runPhoneV020Monkey(page, guard, seed, steps),
    );
  });
});
