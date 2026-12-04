import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { expect, test } from '../fixtures';
import { openSample, ui } from '../helpers/ui';

test.use({ trace: 'off' });
import {
  AI_DIR,
  APP_DIR,
  CURRENT_CHANGE_LABEL,
  CURRENT_REBASELINE_IDS,
  REBASELINES,
  type Box,
  type GuardGroup,
  type PixelGuard,
} from './rebaselines';

const root = join(dirname(fileURLToPath(import.meta.url)), '../..');
const blobCache = new Map<string, string>();
const blobAt = (ref: string | null, file: string) => {
  const key = `${ref ?? 'worktree'}:${file}`;
  let b64 = blobCache.get(key);
  if (b64 === undefined) {
    b64 = (ref ? execFileSync('git', ['show', `${ref}:${file}`], { cwd: root, maxBuffer: 64 * 1024 * 1024 }) : readFileSync(join(root, file))).toString('base64');
    blobCache.set(key, b64);
  }
  return b64;
};

function unexpectedBaselineChanges(diffNames: string[], allowed: Iterable<string>): string[] {
  const ok = new Set(allowed);
  return diffNames.filter((n) => n.startsWith('e2e/__screenshots__/') && !ok.has(n));
}

test(`only the on-purpose baselines of the current change (${CURRENT_CHANGE_LABEL}) changed against the last commit`, () => {
  const out = execFileSync('git', ['diff', '--name-only', 'HEAD', '--', 'e2e/__screenshots__'], { cwd: root, encoding: 'utf8' });
  const names = out.split('\n').map((l) => l.trim()).filter(Boolean);
  const current = CURRENT_REBASELINE_IDS.map((id) => REBASELINES.find((r) => r.id === id));
  const allowed = current.flatMap((r) => [...Object.keys(r?.entries ?? {}), ...Object.keys(r?.removed ?? {})]);
  const ids = CURRENT_REBASELINE_IDS.join(', ').replace(/, ([^,]*)$/, ' or $1');
  expect(unexpectedBaselineChanges(names, allowed), `baselines changed without being listed in ${ids}`).toEqual([]);
});

test('every re-baseline record entry names a baseline that exists and carries a reason; a removed one is gone, with its reason', () => {
  const tracked = execFileSync('git', ['ls-files', '--', 'e2e/__screenshots__'], { cwd: root, encoding: 'utf8' }).split('\n');
  const removedAt = new Map<string, number>();
  REBASELINES.forEach((r, i) => Object.keys(r.removed ?? {}).forEach((f) => removedAt.set(f, i)));
  REBASELINES.forEach((record, i) => {
    for (const [file, why] of Object.entries(record.entries)) {
      if ((removedAt.get(file) ?? -1) < i) expect(tracked, `${file} is a tracked baseline`).toContain(file);
      expect(why.length, `${file} has a reason`).toBeGreaterThan(20);
    }
    for (const [file, why] of Object.entries(record.removed ?? {})) {
      expect(existsSync(join(root, file)), `${file} was removed`).toBe(false);
      expect(why.length, `${file} has a reason`).toBeGreaterThan(20);
    }
  });
});

test('control: the guard flags a modified baseline that is not on the list, and lets a listed one through', () => {
  const fake = [APP_DIR + 'settings.png', APP_DIR + 'editor.png', APP_DIR + 'corkboard.png', 'e2e/__screenshots__/app/other.spec.ts/x.png'];
  expect(unexpectedBaselineChanges(fake, [APP_DIR + 'settings.png'])).toEqual([APP_DIR + 'editor.png', APP_DIR + 'corkboard.png', 'e2e/__screenshots__/app/other.spec.ts/x.png']);
  expect(unexpectedBaselineChanges([APP_DIR + 'settings.png'], [APP_DIR + 'settings.png'])).toEqual([]);
  expect(unexpectedBaselineChanges([], [])).toEqual([]);
});

interface Pixels {
  width: number;
  height: number;
  data: ArrayLike<number>;
}

function firstDifferingRow(a: Pixels, b: Pixels, fromY: number): number | null {
  if (a.width !== b.width || a.height !== b.height) return -1;
  const stride = a.width * 4;
  for (let y = fromY; y < a.height; y++) {
    const o = y * stride;
    for (let i = 0; i < stride; i++) if (a.data[o + i] !== b.data[o + i]) return y;
  }
  return null;
}

const rgba = (w: number, h: number, set: [number, number][] = []): Pixels => {
  const data = new Uint8ClampedArray(w * h * 4).fill(255);
  for (const [x, y] of set) data[(y * w + x) * 4] = 0;
  return { width: w, height: h, data };
};

test('self-test of the pixel guard: a pixel below the bar fails it, one inside the bar passes, a size change fails', () => {
  const bar = 4;
  expect(firstDifferingRow(rgba(10, 12), rgba(10, 12), bar)).toBeNull();
  expect(firstDifferingRow(rgba(10, 12), rgba(10, 12, [[3, 7]]), bar), 'one pixel below the bar').toBe(7);
  expect(firstDifferingRow(rgba(10, 12), rgba(10, 12, [[3, 2]]), bar), 'one pixel inside the bar').toBeNull();
  expect(firstDifferingRow(rgba(10, 12), rgba(10, 12, [[3, 2], [9, 11]]), bar), 'both: the one below counts').toBe(11);
  expect(firstDifferingRow(rgba(10, 12), rgba(10, 13), bar), 'a different size').toBe(-1);
});

function firstDifferenceOutside(a: Pixels, b: Pixels, boxes: Box[]): [number, number] | null {
  if (a.width !== b.width || a.height !== b.height) return [-1, -1];
  for (let y = 0; y < a.height; y++) {
    for (let x = 0; x < a.width; x++) {
      if (boxes.some((box) => y >= box.y && y < box.y + box.height && x >= box.x && x < box.x + box.width)) continue;
      const o = (y * a.width + x) * 4;
      if (a.data[o] !== b.data[o] || a.data[o + 1] !== b.data[o + 1] || a.data[o + 2] !== b.data[o + 2] || a.data[o + 3] !== b.data[o + 3]) return [x, y];
    }
  }
  return null;
}

test('self-test of the box guard: a pixel outside the boxes fails it, one inside either passes, a size change fails', () => {
  const box = { x: 2, y: 2, width: 4, height: 3 };
  const other = { x: 8, y: 9, width: 2, height: 3 };
  expect(firstDifferenceOutside(rgba(10, 12), rgba(10, 12), [box])).toBeNull();
  expect(firstDifferenceOutside(rgba(10, 12), rgba(10, 12, [[3, 3]]), [box]), 'inside the box').toBeNull();
  expect(firstDifferenceOutside(rgba(10, 12), rgba(10, 12, [[6, 3]]), [box]), 'just right of the box').toEqual([6, 3]);
  expect(firstDifferenceOutside(rgba(10, 12), rgba(10, 12, [[3, 5]]), [box]), 'just below the box').toEqual([3, 5]);
  expect(firstDifferenceOutside(rgba(10, 12), rgba(10, 12, [[3, 3], [9, 11]]), [box]), 'both: the one outside counts').toEqual([9, 11]);
  expect(firstDifferenceOutside(rgba(10, 12), rgba(10, 12, [[3, 3], [9, 11]]), [box, other]), 'each inside one of two boxes').toBeNull();
  expect(firstDifferenceOutside(rgba(10, 12), rgba(10, 12, [[7, 6]]), [box, other]), 'between two boxes').toEqual([7, 6]);
  expect(firstDifferenceOutside(rgba(10, 12), rgba(10, 13), [box]), 'a different size').toEqual([-1, -1]);
});

const short = (file: string): string => (file.startsWith(APP_DIR) ? file.slice(APP_DIR.length) : file.startsWith(AI_DIR) ? file.slice(AI_DIR.length) : file);

async function diffOutside(
  page: import('@playwright/test').Page,
  files: string[],
  boxesFor: (file: string) => Box[],
  base: string,
  after: string | null,
): Promise<string[]> {
  const moved: string[] = [];
  for (const file of files) {
    const head = blobAt(base, file);
    const work = blobAt(after, file);
    const at = await page.evaluate(
      async ({ src, head, work, boxes }) => {
        const load = (b64: string) =>
          new Promise<HTMLImageElement>((res, rej) => {
            const im = new Image();
            im.onload = () => res(im);
            im.onerror = () => rej(new Error('image'));
            im.src = `data:image/png;base64,${b64}`;
          });
        const px = (im: HTMLImageElement) => {
          const c = document.createElement('canvas');
          c.width = im.naturalWidth;
          c.height = im.naturalHeight;
          const x = c.getContext('2d')!;
          x.drawImage(im, 0, 0);
          return x.getImageData(0, 0, c.width, c.height);
        };
        const fn = new Function(`return (${src})`)() as (a: ImageData, b: ImageData, boxes: Box[]) => [number, number] | null;
        return fn(px(await load(head)), px(await load(work)), boxes);
      },
      { src: firstDifferenceOutside.toString(), head, work, boxes: boxesFor(file) },
    );
    if (at) moved.push(`${short(file)}: first pixel outside the boxes at ${at.join(',')}`);
  }
  return moved;
}

async function runBarGuard(page: import('@playwright/test').Page, guard: PixelGuard, group: GuardGroup): Promise<void> {
  const names = group.files;
  if (!names.length) return;
  await openSample(page);
  const bar = Math.ceil((await ui(page).app.locator('[data-testid="titlebar"]').boundingBox())!.height);
  expect(bar).toBeGreaterThan(20);
  expect(bar).toBeLessThan(80);
  await page.goto('about:blank');
  const moved: string[] = [];
  for (const file of names) {
    const head = blobAt(guard.base, file);
    const work = blobAt(guard.after, file);
    const row = await page.evaluate(
      async ({ src, head, work, fromY }) => {
        const load = (b64: string) =>
          new Promise<HTMLImageElement>((res, rej) => {
            const im = new Image();
            im.onload = () => res(im);
            im.onerror = () => rej(new Error('image'));
            im.src = `data:image/png;base64,${b64}`;
          });
        const px = (im: HTMLImageElement) => {
          const c = document.createElement('canvas');
          c.width = im.naturalWidth;
          c.height = im.naturalHeight;
          const x = c.getContext('2d')!;
          x.drawImage(im, 0, 0);
          return x.getImageData(0, 0, c.width, c.height);
        };
        const fn = new Function(`return (${src})`)() as (a: ImageData, b: ImageData, y: number) => number | null;
        return fn(px(await load(head)), px(await load(work)), fromY);
      },
      { src: firstDifferingRow.toString(), head, work, fromY: bar },
    );
    if (row !== null) moved.push(`${file}: row ${row}`);
  }
  expect(moved, `shots that moved below the ${bar} px title bar`).toEqual([]);
}

async function runBoxGuard(page: import('@playwright/test').Page, guard: PixelGuard, group: GuardGroup): Promise<void> {
  await page.goto('about:blank');
  expect(
    await diffOutside(page, group.files, (file) => [...group.boxes, ...(guard.perFile?.[file] ?? [])], guard.base, guard.after),
    group.failure ?? 'shots that changed outside their boxes',
  ).toEqual([]);
}

for (const record of REBASELINES) {
  const guard = record.guard;
  if (!guard) continue;
  const details = guard.after && guard.bar !== 'titlebar' ? { tag: '@historical-pixels' } : {};
  for (const group of guard.groups) {
    const run = async ({ page }: { page: import('@playwright/test').Page }) => {
      test.setTimeout(guard.timeout);
      if (guard.bar === 'titlebar') await runBarGuard(page, guard, group);
      else await runBoxGuard(page, guard, group);
    };
    if (group.describe && group.mock) {
      const { describe, mock } = group;
      test.describe(describe, () => {
        test.use({ mockConfig: { seed: mock.seed, settings: { hintsSeen: ['bubble'], locale: mock.locale } }, viewport: { width: 1440, height: 900 } });
        test(group.title, details, run);
      });
    } else {
      test(group.title, details, run);
    }
  }
}
