import type { Page, Route } from '@playwright/test';
import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

import { expect, test } from '../fixtures';
import { cropSideBySide, tile } from '../helpers/frameStrip';
import { CAST, cmDoc, notesGeometry, notesSettled, openSample, openScene, setCaret } from '../helpers/ui';
import { LEAD_IN, LEAD_OUT } from '../../src/lib/components/margin/layout';

const ROOT = resolve(fileURLToPath(new URL('../..', import.meta.url)));
const MOCKUP_HTML = resolve(ROOT, 'design-demos/3-designer.html');
const MOCKUP_PNG = resolve(ROOT, 'design-demos/shots/3-designer-editor.png');

const out = () => `${test.info().project.outputDir}/design-review`;

interface Offsets {
  noteTop: number;
  startX: number;
  startY: number;
  endX: number;
  endY: number;
}
type Measured = Record<'synopsis' | 'codex', Offsets>;

const MOCKUP_LEAD_IN = 8;
const MOCKUP_LEAD_OUT = 10;
const DELIBERATE: Partial<Record<keyof Offsets, number>> = { startX: LEAD_IN - MOCKUP_LEAD_IN, endX: MOCKUP_LEAD_OUT - LEAD_OUT };

async function bundledFonts(page: Page) {
  const css = (await readFile(resolve(ROOT, 'src/lib/styles/fonts.css'), 'utf8'))
    .replace(/'Literata Variable'/g, "'Literata'")
    .replace(/url\('(@fontsource[^']+)'\)/g, (_m, p: string) => `url('https://fonts.gstatic.com/kalem/${p}')`);
  await page.route('https://fonts.googleapis.com/**', (r: Route) => r.fulfill({ contentType: 'text/css', body: css }));
  await page.route('https://fonts.gstatic.com/kalem/**', async (r: Route) => {
    const rel = decodeURIComponent(new URL(r.request().url()).pathname.replace(/^\/kalem\//, ''));
    r.fulfill({ contentType: 'font/woff2', body: await readFile(resolve(ROOT, 'node_modules', rel)) });
  });
  await page.route(/^https?:\/\/(?!fonts\.g)/, (r: Route) => r.abort());
}

async function measureMockup(page: Page): Promise<{ offsets: Measured; margin: { x: number; right: number }; textRight: number }> {
  await page.setViewportSize({ width: 1440, height: 900 });
  await bundledFonts(page);
  await page.goto(pathToFileURL(MOCKUP_HTML).href);
  await page.evaluate(() => document.fonts.ready);
  expect(await page.evaluate(() => document.fonts.check('18px Literata')), 'Literata loaded for the mockup').toBe(true);
  await page.waitForTimeout(800);
  return page.evaluate(() => {
    const svg = document.getElementById('leaders') as unknown as SVGSVGElement;
    const textcol = document.querySelector('.textcol')!.getBoundingClientRect();
    const paths = [...svg.querySelectorAll('path')].map((p) => {
      const m = p.getScreenCTM()!;
      const pt = (d: number) => {
        const q = p.getPointAtLength(d);
        return { x: q.x * m.a + q.y * m.c + m.e, y: q.x * m.b + q.y * m.d + m.f };
      };
      return { start: pt(0), end: pt(p.getTotalLength()) };
    });
    const one = (note: Element, anchor: Element) => {
      const n = note.getBoundingClientRect();
      const a = (anchor.getClientRects()[0] ?? anchor.getBoundingClientRect()) as DOMRect;
      const l = paths.reduce((best, p) => (Math.abs(p.end.y - (n.top + 9)) < Math.abs(best.end.y - (n.top + 9)) ? p : best));
      return { noteTop: n.top - a.top, startX: l.start.x - textcol.right, startY: l.start.y - a.top, endX: l.end.x - n.left, endY: l.end.y - n.top };
    };
    const margin = document.getElementById('margin')!.getBoundingClientRect();
    return {
      offsets: {
        synopsis: one(document.querySelector('.note.syn')!, document.getElementById('h-title')!),
        codex: one(document.getElementById('codexNote')!, document.getElementById('a-kai')!),
      },
      margin: { x: margin.x, right: margin.right },
      textRight: textcol.right,
    };
  });
}

test.use({ mockConfig: { seed: 'mockup' }, viewport: { width: 1440, height: 900 }, colorScheme: 'dark' });

test('fidelity: ours next to the mockup (3-designer-editor.png), margin offsets within 4 px', async ({ page }) => {
  test.setTimeout(60_000);
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
  await expect(u.detailsToggle).toHaveAttribute('aria-expanded', 'false');
  await expect(u.cmEditor).toHaveAttribute('data-paragraphs', 'book');
  const doc = await cmDoc(page);
  const kaiAt = doc.indexOf('Kai Asano');
  await setCaret(page, kaiAt);
  await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
  await page.mouse.move(0, 0);
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(500);
  await notesSettled(page);

  const g = await notesGeometry(page);
  const kaiTop = await page.evaluate((from) => {
    type V = { posAtDOM(n: Node, o?: number): number };
    const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as unknown as { cmTile: { root: { view: V } } }).cmTile.root.view;
    const mark = [...document.querySelectorAll('[data-testid="editor-host"] .cm-codex-mention')].find((m) => view.posAtDOM(m, 0) === from)!;
    return mark.getClientRects()[0].top;
  }, kaiAt);
  const ourOne = (kind: 'synopsis' | 'codex', anchorTop: number): Offsets => {
    const n = g.notes.find((x) => x.kind === kind)!;
    expect(n, `our ${kind} note`).toBeDefined();
    const l = g.leaders.find((x) => x.id === n.id)!;
    return { noteTop: n.box.y - anchorTop, startX: l.start.x - g.columnRight, startY: l.start.y - anchorTop, endX: l.end.x - n.box.x, endY: l.end.y - n.box.y };
  };
  const ours: Measured = { synopsis: ourOne('synopsis', g.title!.y), codex: ourOne('codex', kaiTop) };

  const mp = await page.context().newPage();
  const mock = await measureMockup(mp);
  await mp.close();

  const rows = (['synopsis', 'codex'] as const).flatMap((kind) =>
    (Object.keys(ours[kind]) as (keyof Offsets)[]).map((k) => ({
      note: kind,
      offset: k,
      ours: +ours[kind][k].toFixed(1),
      mockup: +mock.offsets[kind][k].toFixed(1),
      diff: +(ours[kind][k] - mock.offsets[kind][k]).toFixed(1),
      deliberate: DELIBERATE[k] ?? 0,
    })),
  );
  console.log('fidelity offsets (px; note top and leader start from the anchor, leader end from the note):');
  console.table(rows);
  await test.info().attach('fidelity-offsets.json', { body: JSON.stringify({ ours, mockup: mock.offsets }, null, 2), contentType: 'application/json' });

  await mkdir(out(), { recursive: true });
  const oursPng = await page.screenshot({ scale: 'css', caret: 'hide' });
  await writeFile(`${out()}/fidelity-ours.png`, oursPng);
  await copyFile(MOCKUP_PNG, `${out()}/fidelity-mockup.png`);
  const mockPng = await readFile(MOCKUP_PNG);
  await writeFile(`${out()}/fidelity-side-by-side.png`, await tile(page, [oursPng, mockPng], [0, 0], 2, 1440, ['ours (seed mockup)', 'mockup (3-designer-editor.png)']));
  const marginOf = (left: number, right: number) => ({ x: Math.max(0, left - 24), y: 40, width: Math.min(1440, right + 8) - Math.max(0, left - 24), height: 860 });
  const ourMargin = (await page.getByTestId('margin').boundingBox())!;
  await writeFile(
    `${out()}/fidelity-margin.png`,
    await cropSideBySide(page, [
      { png: oursPng, rect: marginOf(g.columnRight, ourMargin.x + ourMargin.width), label: 'ours' },
      { png: mockPng, rect: marginOf(mock.textRight, mock.margin.right), label: 'mockup' },
    ]),
  );

  for (const r of rows) {
    const what = `${r.note} ${r.offset}: ours ${r.ours} vs mockup ${r.mockup}`;
    if (r.deliberate) expect(Math.abs(r.diff - r.deliberate), `${what} (deliberate ${r.deliberate > 0 ? '+' : ''}${r.deliberate})`).toBeLessThanOrEqual(2);
    else expect(Math.abs(r.diff), what).toBeLessThanOrEqual(4);
  }
});
