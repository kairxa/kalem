import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { chromium, type Browser, type Page } from '@playwright/test';
import { COMIC_ROUGH_SVGS } from './readme-comic-roughs';

const ROOT = resolve(import.meta.dirname, '..');
const OUT_DIR = join(ROOT, 'docs', 'screenshots');
const PORT = 1423;
const URL = `http://127.0.0.1:${PORT}/`;
const PIXEL7_UA =
  'Mozilla/5.0 (Linux; Android 14; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Mobile Safari/537.36';
const TABLET_UA =
  'Mozilla/5.0 (Linux; Android 14; Pixel Tablet) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36';

type Scheme = 'dark' | 'light';

async function waitForServer(url: string, timeoutMs = 20_000): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(url);
      if (res.ok) return;
    } catch {
      await new Promise((r) => setTimeout(r, 200));
    }
  }
  throw new Error(`Timed out waiting for ${url}`);
}

function startMockServer(): ChildProcess {
  return spawn('bun', ['x', 'vite', '--mode', 'mock', '--port', String(PORT), '--host', '127.0.0.1'], {
    cwd: ROOT,
    stdio: 'ignore',
  });
}

function toWebp(pngPath: string, webpPath: string, maxWidth: number): void {
  execFileSync(
    'ffmpeg',
    [
      '-y',
      '-loglevel',
      'error',
      '-i',
      pngPath,
      '-vf',
      `scale='min(${maxWidth},iw)':-1:flags=lanczos`,
      '-c:v',
      'libwebp',
      '-lossless',
      '0',
      '-quality',
      '90',
      '-compression_level',
      '6',
      webpPath,
    ],
    { stdio: 'inherit' },
  );
}

async function capture(page: Page, tmp: string, name: string, maxWidth: number): Promise<void> {
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(250);
  const png = join(tmp, `${name}.png`);
  const webp = join(OUT_DIR, `${name}.webp`);
  await page.screenshot({ path: png });
  toWebp(png, webp, maxWidth);
  const kb = Math.round(statSync(webp).size / 1024);
  console.log(`saved docs/screenshots/${name}.webp (${kb} KB)`);
}

async function openBinderScene(page: Page, title: string): Promise<void> {
  const row = page
    .getByRole('treeitem')
    .filter({ has: page.getByTestId('binder-node-title').getByText(title, { exact: true }) })
    .first();
  await row.waitFor({ state: 'visible' });
  await row.click();
}

async function openSampleDesktop(page: Page): Promise<void> {
  await page.goto(URL, { waitUntil: 'networkidle' });
  await page.getByTestId('recent-item').first().click();
  await openBinderScene(page, 'Platform at Dusk');
  await page.getByTestId('editor-host').waitFor({ state: 'visible' });
  await page.waitForTimeout(300);
}

async function captureDesktop(browser: Browser, tmp: string, scheme: Scheme): Promise<void> {
  const ctx = await browser.newContext({
    viewport: { width: 1360, height: 850 },
    colorScheme: scheme,
    deviceScaleFactor: 2,
  });
  const page = await ctx.newPage();
  await openSampleDesktop(page);
  await capture(page, tmp, `hero-write-${scheme}`, 1440);

  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByTestId('spine-plot').click();
  await page.getByTestId('plot-view').waitFor({ state: 'visible' });
  await page.waitForTimeout(350);
  await capture(page, tmp, `planning-plot-${scheme}`, 1280);

  await page.getByTestId('plot-timeline').click();
  await page.getByTestId('timeline-view').waitFor({ state: 'visible' });
  await page.waitForTimeout(450);
  await capture(page, tmp, `planning-timeline-${scheme}`, 1280);

  await ctx.close();
}

const COMIC_SAMPLE = [
  '## Page — Low Tide',
  '',
  '### Panel',
  '[wide] Shiomi Harbour under amber dusk; rain ripples across the ferry slip.',
  'SFX: SHAAA—',
  '',
  '### Panel',
  '[medium] Mara checks the brass pocket watch beside the ticket booth.',
  'MARA: The 18:10 is never late.',
  '',
  '### Panel',
  '[close] The ticket clerk slides a damp paper stub under the glass.',
  'CLERK: Last boat left early.',
  '',
  '## Page — The Lantern',
  '',
  '### Panel',
  '[wide] A single amber lantern bobs beyond the breakwater fog.',
  'SFX: BOOOOM',
  '',
  '### Panel',
  '[close] Mara’s eyes widen as the hull emerges from the mist.',
  'MARA: Wait—someone is still on board.',
  '',
  '### Panel',
  '[medium] Rain beads along the iron railing; a silhouette raises a hand.',
  '',
  '## Page — Crossing',
  '',
  '### Panel',
  '[wide] The gangplank drops onto wet timber with a hollow ring.',
  'SFX: KLANG!',
  '',
  '### Panel',
  '[close] Kai steps beneath the canopy, holding the dry stationery parcel.',
  'KAI: Told you I’d catch the tide.',
].join('\n');

async function svgToPngBase64(page: Page, svg: string): Promise<string> {
  return page.evaluate(async (markup) => {
    const img = new Image();
    const url = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(markup)}`;
    await new Promise<void>((res, rej) => {
      img.onload = () => res();
      img.onerror = () => rej(new Error('svg load failed'));
      img.src = url;
    });
    const canvas = document.createElement('canvas');
    canvas.width = 700;
    canvas.height = 990;
    const ctx = canvas.getContext('2d')!;
    ctx.drawImage(img, 0, 0, 700, 990);
    return canvas.toDataURL('image/png').replace(/^data:image\/png;base64,/, '');
  }, svg);
}

async function attachComicRoughs(page: Page): Promise<void> {
  for (let i = 0; i < COMIC_ROUGH_SVGS.length; i++) {
    const b64 = await svgToPngBase64(page, COMIC_ROUGH_SVGS[i]);
    const path = `/mock/roughs/page-${i + 1}.png`;
    await page.evaluate(
      ([p, data]) => {
        const w = window as Window & {
          __kalemMock?: {
            hostFile: (path: string, value: { b64: string }) => void;
            dialog: (v: string | null) => void;
          };
        };
        w.__kalemMock?.hostFile(p, { b64: data });
        w.__kalemMock?.dialog(p);
      },
      [path, b64] as const,
    );
    await page.getByTestId('inspector-more-btn').click();
    await page.getByTestId('inspector-attach-rough').click();
    await page.waitForTimeout(250);
    if (i < COMIC_ROUGH_SVGS.length - 1) {
      await page.getByTestId('inspector-next-page').click();
      await page.waitForTimeout(150);
    }
  }
  await page.getByTestId('inspector-prev-page').click();
  await page.waitForTimeout(200);
  await page.evaluate(() => {
    const active = document.querySelector<HTMLElement>('[data-testid="storyboard-board"] .b5-card.is-selected');
    active?.scrollIntoView({ block: 'start', behavior: 'instant' });
  });
}

async function captureComicDesktop(browser: Browser, tmp: string, scheme: Scheme): Promise<void> {
  const ctx = await browser.newContext({
    viewport: { width: 1360, height: 850 },
    colorScheme: scheme,
    deviceScaleFactor: 2,
  });
  const page = await ctx.newPage();
  await page.goto(URL, { waitUntil: 'networkidle' });
  await page.getByTestId('welcome-template-comic').click();
  await page.getByTestId('welcome-title').fill('Lanterns Over Harbor');
  await page.evaluate(() => {
    const w = window as Window & { __kalemMock?: { dialog: (v: string | null) => void } };
    w.__kalemMock?.dialog('/home/writer/kalem-projects');
  });
  await page.getByTestId('welcome-create').click();
  await openBinderScene(page, 'Chapter 1');
  await page.getByTestId('storyboard-board').waitFor({ state: 'visible' });
  await page.getByRole('button', { name: /Full script/i }).click();
  await page.locator('[data-testid="editor-host"] .cm-content').waitFor({ state: 'visible' });
  await page.evaluate((text) => {
    const content = document.querySelector<
      HTMLElement & {
        cmTile?: { root?: { view?: { state: { doc: { length: number } }; dispatch: (tr: unknown) => void } } };
      }
    >('[data-testid="editor-host"] .cm-content');
    const view = content?.cmTile?.root?.view;
    if (!view) return;
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
  }, COMIC_SAMPLE);
  await page.waitForTimeout(300);
  await page.getByTestId('storyboard-mode-board').click();
  await page.getByTestId('storyboard-board').waitFor({ state: 'visible' });
  await attachComicRoughs(page);
  await page.getByTestId('contents-toggle').click();
  await page.waitForTimeout(450);
  await capture(page, tmp, `comic-studio-${scheme}`, 1440);
  await ctx.close();
}

async function capturePhone(browser: Browser, tmp: string, scheme: Scheme): Promise<void> {
  const ctx = await browser.newContext({
    viewport: { width: 390, height: 844 },
    userAgent: PIXEL7_UA,
    hasTouch: true,
    isMobile: true,
    colorScheme: scheme,
    deviceScaleFactor: 2,
  });
  const page = await ctx.newPage();
  await page.goto(URL, { waitUntil: 'networkidle' });
  await page.getByTestId('recent-item').first().click();
  await page.getByTestId('contents-toggle').waitFor({ state: 'visible' });
  await page.getByTestId('contents-toggle').click();
  await openBinderScene(page, 'Platform at Dusk');
  await page.getByTestId('editor-host').waitFor({ state: 'visible' });
  await page.waitForTimeout(350);
  await capture(page, tmp, `mobile-phone-write-${scheme}`, 640);

  await page.getByTestId('mobile-room-toggle').click();
  await page.getByTestId('mobile-room-menu').waitFor({ state: 'visible' });
  await page.getByTestId('view-tab-plot').click();
  await page.getByTestId('plot-phone').waitFor({ state: 'visible' });
  await page.waitForTimeout(350);
  await capture(page, tmp, `mobile-phone-plot-${scheme}`, 640);

  await ctx.close();
}

async function captureTablet(browser: Browser, tmp: string, scheme: Scheme): Promise<void> {
  const ctx = await browser.newContext({
    viewport: { width: 1180, height: 820 },
    userAgent: TABLET_UA,
    hasTouch: true,
    isMobile: false,
    colorScheme: scheme,
    deviceScaleFactor: 2,
  });
  const page = await ctx.newPage();
  await page.goto(URL, { waitUntil: 'networkidle' });
  await page.getByTestId('recent-item').first().click();
  await openBinderScene(page, 'Platform at Dusk');
  await page.getByTestId('editor-host').waitFor({ state: 'visible' });
  await page.getByTestId('contents-toggle').click();
  await page.waitForTimeout(350);
  await capture(page, tmp, `mobile-tablet-land-${scheme}`, 1280);
  await ctx.close();
}

async function main(): Promise<void> {
  mkdirSync(OUT_DIR, { recursive: true });
  const onlyComic = process.argv.includes('--comic');
  const tmp = mkdtempSync(join(tmpdir(), 'kalem-readme-shots-'));
  const server = startMockServer();
  let browser: Browser | undefined;
  try {
    await waitForServer(URL);
    browser = await chromium.launch();
    for (const scheme of ['dark', 'light'] as const) {
      if (!onlyComic) await captureDesktop(browser, tmp, scheme);
      await captureComicDesktop(browser, tmp, scheme);
      if (!onlyComic) {
        await capturePhone(browser, tmp, scheme);
        await captureTablet(browser, tmp, scheme);
      }
    }
  } finally {
    await browser?.close();
    server.kill('SIGTERM');
    rmSync(tmp, { recursive: true, force: true });
  }
}

await main();
