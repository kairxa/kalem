import type { TestInfo } from '@playwright/test';

import { test } from '../fixtures';
import { installPersistentIpcErrorRecorder, parseEnvInt } from './monkey-core';
import { runDesktopPublishMonkey } from './publish-monkey';
import { runDesktopStoryboardMonkey } from './storyboard-desktop-monkey';
import { runPhoneSketchMonkey, runTabletStoryboardMonkey } from './storyboard-mobile-monkey';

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

test.describe('Desktop Comic Studio, Sketch & Drawing Export monkey', () => {
  test.use({
    mockConfig: {
      reopenAtStart: true,
    },
  });

  test('preserves script/panel oracle, sketches, drawing exports, and overlay hygiene', async ({ page, guard }, testInfo: TestInfo) => {
    const seed = parseEnvInt('KALEM_MONKEY_SEED', 1337, 0);
    const steps = parseEnvInt('KALEM_STORYBOARD_MONKEY_STEPS', 45, 1);
    test.setTimeout(Math.max(180_000, steps * 3_000));
    await installPersistentIpcErrorRecorder(page);
    await attachRun(testInfo, 'monkey-replay-desktop-storyboard.txt', () =>
      runDesktopStoryboardMonkey(page, guard, seed, steps),
    );
  });
});

test.describe('Android Tablet Comic Studio & rotation monkey', () => {
  test.use({
    viewport: { width: 1280, height: 800 },
    userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
    hasTouch: true,
    isMobile: false,
    mockConfig: {
      reopenAtStart: true,
    },
  });

  test('survives landscape Studio <-> portrait rotation, visibility flush, and Sketch Share', async ({ page, guard }, testInfo: TestInfo) => {
    const seed = parseEnvInt('KALEM_MONKEY_SEED', 1337, 0);
    const steps = parseEnvInt('KALEM_TABLET_MONKEY_STEPS', 30, 1);
    test.setTimeout(Math.max(150_000, steps * 3_500));
    await installPersistentIpcErrorRecorder(page);
    await attachRun(testInfo, 'monkey-replay-tablet-storyboard.txt', () =>
      runTabletStoryboardMonkey(page, guard, seed, steps),
    );
  });
});

test.describe('Android Phone Sketch canvas & SketchShareSheet monkey', () => {
  test.use({
    viewport: { width: 412, height: 839 },
    userAgent: 'Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36',
    hasTouch: true,
    isMobile: true,
    mockConfig: {
      reopenAtStart: true,
    },
  });

  test('preserves strokes, pen-only toggle, Panels drawer IME, and SketchShareSheet Back unwind', async ({ page, guard }, testInfo: TestInfo) => {
    const seed = parseEnvInt('KALEM_MONKEY_SEED', 1337, 0);
    const steps = parseEnvInt('KALEM_PHONE_SKETCH_MONKEY_STEPS', 28, 1);
    test.setTimeout(Math.max(150_000, steps * 3_500));
    await installPersistentIpcErrorRecorder(page);
    await attachRun(testInfo, 'monkey-replay-phone-sketch.txt', () =>
      runPhoneSketchMonkey(page, guard, seed, steps),
    );
  });
});

test.describe('Desktop Kalem Publish monkey', () => {
  test.use({
    mockConfig: {
      capabilities: { publish: true },
      publish: {
        signedIn: false,
        syncSignedIn: true,
        takenSlugs: ['taken-book'],
      },
    },
  });

  test('survives wizard 409, weekly drop, fault injection, settings sign-out, and mid-sheet project switch', async ({ page, guard }, testInfo: TestInfo) => {
    const seed = parseEnvInt('KALEM_MONKEY_SEED', 1337, 0);
    const steps = parseEnvInt('KALEM_PUBLISH_MONKEY_STEPS', 32, 1);
    test.setTimeout(Math.max(180_000, steps * 4_000));
    await installPersistentIpcErrorRecorder(page);
    await attachRun(testInfo, 'monkey-replay-desktop-publish.txt', () =>
      runDesktopPublishMonkey(page, guard, seed, steps),
    );
  });
});
