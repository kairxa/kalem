import { chromium } from 'playwright';
import { mkdirSync } from 'node:fs';
import { basename, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const CANVASES: Record<string, [number, number]> = {
  floor: [360, 800],
  pixel7: [412, 839],
  phone: [493, 1067],
  'phone-land': [1067, 493],
  tab: [825, 1318],
  'tab-land': [1318, 825],
};
const ALL = Object.keys(CANVASES);
const PHONES = ['floor', 'pixel7', 'phone', 'phone-land'];

const STATES: Record<string, string[]> = {
  write: ALL,
  'write-kb': [...PHONES, 'tab'],
  select: PHONES,
  contents: ALL.filter((c) => c !== 'tab-land'),
  'row-menu': PHONES,
  notes: ALL,
  'add-comment': PHONES,
  codex: [...PHONES, 'tab'],
  focus: ALL,
  'focus-kb': PHONES,
  board: ['tab', 'tab-land'],
  'phone-settings': PHONES,
  'not-yet': PHONES,
};

interface Shot { canvas: string; state: string; theme?: 'light'; lang?: 'id' }

const shots: Shot[] = [
  ...Object.entries(STATES).flatMap(([state, canvases]) => canvases.map((canvas) => ({ canvas, state }))),
  { canvas: 'phone', state: 'write', theme: 'light' },
  { canvas: 'floor', state: 'contents', lang: 'id' },
  { canvas: 'floor', state: 'phone-settings', lang: 'id' },
];
const KEY = new Set(['phone/write', 'phone/write-kb', 'phone/notes', 'phone-land/write-kb', 'tab-land/write']);

const [html, out, flag] = process.argv.slice(2);
if (!html || !out) {
  console.error('usage: bun design/mobile/shoot.ts <direction.html> <out dir> [--key]');
  process.exit(2);
}
const page0 = pathToFileURL(resolve(html)).href;
const prefix = basename(html)[0];
const wanted = flag === '--key' ? shots.filter((s) => !s.theme && !s.lang && KEY.has(`${s.canvas}/${s.state}`)) : shots;
mkdirSync(out, { recursive: true });

const browser = await chromium.launch();
const failures: string[] = [];
try {
  for (const s of wanted) {
    const [width, height] = CANVASES[s.canvas];
    const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 1, hasTouch: true });
    const page = await context.newPage();
    const errors: string[] = [];
    page.on('pageerror', (e) => errors.push(e.message));
    const q = new URLSearchParams({ canvas: s.canvas, shot: '1', ...(s.theme && { theme: s.theme }), ...(s.lang && { lang: s.lang }) });
    await page.goto(`${page0}?${q}#${s.state}`, { waitUntil: 'networkidle' });
    await page.evaluate(() => document.fonts.ready);
    const name = `${prefix}-${s.canvas}-${s.state}${s.theme ? '-light' : ''}${s.lang ? '-id' : ''}.png`;
    await page.screenshot({ path: `${out}/${name}` });
    if (errors.length) failures.push(`${name}: ${errors.join('; ')}`);
    await context.close();
  }
} finally {
  await browser.close();
}
console.log(`${wanted.length} shots in ${out}`);
if (failures.length) {
  console.error(`page errors:\n${failures.join('\n')}`);
  process.exit(1);
}
