import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { expect, type Locator, type Page } from '@playwright/test';

import { PLOT_EMPTY_TITLE } from '../../src/dev/mock-backend';
import type { BinderNode, BinderTree, CountUnit, PlotStructure } from '../../src/lib/ipc/index';
import { mock } from './ipc';
import { gotoWelcome, settled, ui, type Ui } from './ui';

export const tid = (page: Page, id: string) => page.getByTestId(id);

export async function openPlotEmpty(page: Page): Promise<Ui> {
  const u = await gotoWelcome(page);
  await u.recent(PLOT_EMPTY_TITLE).click();
  await expect(u.tree).toBeVisible();
  await settled(page);
  return u;
}

export async function openPlot(page: Page): Promise<Ui> {
  const u = ui(page);
  await page.keyboard.press('Control+5');
  await expect(u.app).toHaveAttribute('data-view', 'plot');
  await expect(tid(page, 'plot-grid').or(tid(page, 'plot-empty')).first()).toBeVisible();
  return u;
}

export const columnHeader = (page: Page, title: string): Locator =>
  page.locator('[data-testid="plot-column"]').filter({ has: page.getByTestId('plot-column-title').getByText(title, { exact: true }) });

export async function column(page: Page, title: string): Promise<string> {
  const key = await columnHeader(page, title).getAttribute('data-column');
  if (key === null) throw new Error(`no column titled ${title}`);
  return key;
}

export async function cell(page: Page, columnTitle: string, plotlineId: string): Promise<Locator> {
  return cellByKey(page, await column(page, columnTitle), plotlineId);
}

export const cellByKey = (page: Page, columnKey: string, plotlineId: string): Locator =>
  page.locator(`[data-testid="plot-cell"][data-column="${columnKey}"][data-plotline="${plotlineId}"]`);

export const cardTitles = (c: Locator): Promise<string[]> => c.getByTestId('plot-card-title').allInnerTexts();

export function card(page: Page, title: string, plotlineId?: string): Locator {
  const scope = plotlineId === undefined ? page.getByTestId('plot-grid') : page.locator(`[data-testid="plot-cell"][data-plotline="${plotlineId}"]`);
  return scope.getByTestId('plot-card').filter({ has: page.getByTestId('plot-card-title').getByText(title, { exact: true }) });
}

export async function columns(page: Page): Promise<{ key: string; kind: string; title: string; kicker: string }[]> {
  return page.getByTestId('plot-column').evaluateAll((els) =>
    els.map((el) => ({
      key: el.getAttribute('data-column') ?? '',
      kind: el.getAttribute('data-kind') ?? '',
      title: el.querySelector('[data-testid="plot-column-title"]')?.textContent?.trim() ?? '',
      kicker: el.querySelector('[data-testid="plot-column-kicker"]')?.textContent?.trim() ?? '',
    })),
  );
}

export async function rows(page: Page): Promise<{ plotline: string; title: string }[]> {
  return page.getByTestId('plot-row').evaluateAll((els) =>
    els.map((el) => ({ plotline: el.getAttribute('data-plotline') ?? '', title: el.querySelector('[data-testid="plot-row-title"]')?.textContent?.trim() ?? '' })),
  );
}

export async function gridCards(page: Page): Promise<Record<string, Record<string, string[]>>> {
  return page.getByTestId('plot-cell').evaluateAll((els) => {
    const out: Record<string, Record<string, string[]>> = {};
    for (const el of els) {
      const titles = [...el.querySelectorAll('[data-testid="plot-card-title"]')].map((t) => t.textContent?.trim() ?? '');
      if (!titles.length) continue;
      const col = el.getAttribute('data-column') ?? '';
      (out[col] ??= {})[el.getAttribute('data-plotline') ?? ''] = titles;
    }
    return out;
  });
}

export interface DragOptions {
  before?: Locator;
  shift?: boolean;
  release?: boolean;
  noScroll?: boolean;
}

export async function gridIdle(page: Page): Promise<void> {
  await expect(tid(page, 'plot-scroll')).not.toHaveClass(/\bscrolling\b/);
}

async function hitPoint(el: Locator, fractions = [0.5, 0.7, 0.85, 0.3]): Promise<{ x: number; y: number }> {
  const b = (await el.boundingBox())!;
  for (const f of fractions) {
    const x = b.x + b.width / 2;
    const y = b.y + b.height * f;
    const hit = await el.evaluate((node, [px, py]) => {
      const top = document.elementFromPoint(px, py);
      return !!top && node.contains(top);
    }, [x, y] as const);
    if (hit) return { x, y };
  }
  throw new Error(`no visible point inside the element at ${JSON.stringify(b)}`);
}

export async function dragCard(page: Page, source: Locator, targetCell: Locator, opts: DragOptions = {}): Promise<void> {
  if (!opts.noScroll) {
    await targetCell.scrollIntoViewIfNeeded();
    await source.scrollIntoViewIfNeeded();
  }
  await gridIdle(page);
  const from = await hitPoint(source);
  const target = opts.before ?? targetCell;
  const to = opts.before ? { x: (await target.boundingBox())!.x + (await target.boundingBox())!.width / 2, y: (await target.boundingBox())!.y + (await target.boundingBox())!.height * 0.25 } : await hitPoint(target, [0.5, 0.7, 0.3]);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 10, from.y + 6, { steps: 3 });
  await page.mouse.move(to.x, to.y, { steps: 10 });
  if (opts.shift) await page.keyboard.down('Shift');
  await page.mouse.move(to.x + 1, to.y + 1, { steps: 2 });
  await page.waitForTimeout(40);
  if (opts.release === false) return;
  await page.mouse.up();
  if (opts.shift) await page.keyboard.up('Shift');
}

export async function kalemYaml(page: Page): Promise<string> {
  return (await mock.disk(page))['kalem.yaml'];
}

export async function diskText(page: Page, suffix: string): Promise<string> {
  const disk = await mock.disk(page);
  const key = Object.keys(disk).find((p) => p.endsWith(suffix));
  if (!key) throw new Error(`no file ending ${suffix} on the mock disk: ${Object.keys(disk).filter((k) => !k.startsWith('.kalem')).join(', ')}`);
  return disk[key];
}

export async function manuscriptFiles(page: Page): Promise<Record<string, string>> {
  const disk = await mock.disk(page);
  return Object.fromEntries(Object.entries(disk).filter(([p]) => p.startsWith('manuscript/')));
}

export async function orderLine(page: Page, suffix: string): Promise<string> {
  return (await diskText(page, suffix)).split('\n').find((l) => l.startsWith('order:')) ?? '';
}

export async function rootId(page: Page): Promise<string> {
  return (await mock.tree(page)).manuscript.id;
}

export function plotBlock(yaml: string): string {
  const lines = yaml.split('\n');
  const at = lines.findIndex((l) => l === 'plot:');
  if (at < 0) return '';
  let end = at + 1;
  while (end < lines.length && /^\s+\S/.test(lines[end])) end++;
  return lines.slice(at, end).join('\n') + '\n';
}

export interface ExpectedBeat {
  id: string;
  expected: number;
  expectedEnd: number | null;
  actual: number | null;
  actualEnd: number | null;
  scenes: string[];
}

export function expectedBeats(tree: BinderTree, plot: { structure: PlotStructure | null }, unit: CountUnit): ExpectedBeat[] {
  if (!plot.structure) return [];
  const docs: BinderNode[] = [];
  const walk = (n: BinderNode) => {
    if (n.kind === 'doc') docs.push(n);
    else n.children.forEach(walk);
  };
  walk(tree.manuscript);
  const total = docs.reduce((sum, d) => sum + d.counts[unit], 0);
  let before = 0;
  const spans = docs.map((d, i) => {
    const span: [number, number] = total > 0 ? [before / total, (before + d.counts[unit]) / total] : [i / docs.length, (i + 1) / docs.length];
    before += d.counts[unit];
    return { id: d.id, beat: typeof d.meta.beat === 'string' ? d.meta.beat.trim() : '', span };
  });
  return plot.structure.beats.map((b) => {
    const held = spans.filter((x) => x.beat === b.id);
    return {
      id: b.id,
      expected: b.at / 100,
      expectedEnd: b.end === null ? null : b.end / 100,
      actual: held.length ? held[0].span[0] : null,
      actualEnd: held.length ? held[held.length - 1].span[1] : null,
      scenes: held.map((h) => h.id),
    };
  });
}

export async function plotInfo(page: Page) {
  return page.evaluate(() => {
    const m = window.__kalemMock!;
    return JSON.parse(JSON.stringify(m.backend.snapshot(m.backend.open!).project)) as { plot: { structure: PlotStructure | null; columns: { id: string; title: string | null; parent: string; after: string | null }[] }; plotlines: { id: string; name: string | null }[]; logline: string | null; synopsis: string | null };
  });
}

export const WRITE_COMMANDS = ['node_create', 'node_move', 'node_rename', 'node_trash', 'node_restore', 'doc_set_meta', 'doc_write', 'plotlines_set', 'plot_set', 'fields_set'];

const BEATS_FILE = join(dirname(fileURLToPath(import.meta.url)), '../../src-tauri/resources/beats.v1.json');
export function builtinTemplate(id: string): { id: string; at: number; end?: number }[] {
  const all = JSON.parse(readFileSync(BEATS_FILE, 'utf8')) as { templates: { id: string; beats: { id: string; at: number; end?: number }[] }[] };
  const found = all.templates.find((x) => x.id === id);
  if (!found) throw new Error(`no template ${id}`);
  return found.beats;
}

export function percentRe(locale: string, fraction: number): RegExp {
  const s = new Intl.NumberFormat(locale, { style: 'percent' }).format(fraction);
  return new RegExp(s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/[\s\u00a0\u202f]/g, '[\\s\u00a0\u202f]'));
}

export function chapterOf(tree: BinderTree, id: string): string | null {
  let found: string | null = null;
  const walk = (n: BinderNode, parent: BinderNode | null) => {
    if (n.id === id) found = parent?.id ?? null;
    n.children.forEach((c) => walk(c, n));
  };
  walk(tree.manuscript, null);
  return found;
}

export async function addPlotline(page: Page, name: string): Promise<void> {
  const before = (await mock.plotWrites(page)).length;
  await tid(page, 'plot-add-plotline').click();
  await expect(page.locator('input:focus')).toBeVisible();
  await page.keyboard.type(name);
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await mock.plotWrites(page)).length).toBe(before + 1);
}

export async function addColumn(page: Page): Promise<void> {
  const before = (await mock.plotWrites(page)).length;
  await tid(page, 'plot-add-column').click();
  await expect.poll(async () => (await mock.plotWrites(page)).length).toBe(before + 1);
}

export async function typeStub(page: Page, text: string): Promise<void> {
  await page.keyboard.type(text);
  await expect(tid(page, 'plot-cell-input')).toHaveValue(text);
  await page.keyboard.press('Enter');
}

