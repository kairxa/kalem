import type { Locator, Page, TestInfo } from '@playwright/test';
import { mkdir, writeFile } from 'node:fs/promises';
import { dirname } from 'node:path';

interface ClipBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface FrameStripOptions {
  frames?: number;
  intervalMs?: number;
  clip?: Locator;
  region?: ClipBox | (() => Promise<ClipBox | null>);
  columns?: number;
  playbackRate?: number;
  tileWidth?: number;
  settle?: () => Promise<void>;
  beforeFrame?: (i: number, n: number) => Promise<void>;
  waitForStart?: () => Promise<void>;
}

export interface FrameStrip {
  path: string;
  times: number[];
  frames: Buffer[];
  region: ClipBox | null;
}

interface SeekAnimationOptions {
  selector: string;
  seekSelector?: string;
  scope?: 'target' | 'document';
  maxSeek?: number;
  startTimeout?: number;
  settleTimeout?: number;
  waitForDocumentIdle?: boolean;
  afterSettle?: () => Promise<void>;
  label?: string;
}

export async function paddedBox(
  page: Page,
  selector: string,
  pad: { padX?: number; padY?: number } = {},
): Promise<ClipBox> {
  const raw = await page.locator(selector).first().boundingBox();
  if (!raw) throw new Error(`paddedBox: element ${selector} has no bounding box`);
  const vp = page.viewportSize() ?? { width: 1440, height: 900 };
  const padX = pad.padX ?? 80;
  const padY = pad.padY ?? 48;
  const x = Math.max(0, Math.floor(raw.x - padX));
  const y = Math.max(0, Math.floor(raw.y - padY));
  const right = Math.min(vp.width, Math.ceil(raw.x + raw.width + padX));
  const bottom = Math.min(vp.height, Math.ceil(raw.y + raw.height + padY));
  return { x, y, width: Math.max(1, right - x), height: Math.max(1, bottom - y) };
}

export function seekAnimation(
  page: Page,
  opts: SeekAnimationOptions,
): Pick<FrameStripOptions, 'playbackRate' | 'intervalMs' | 'waitForStart' | 'beforeFrame' | 'settle'> {
  const target = opts.selector;
  const scope = opts.seekSelector ?? opts.selector;
  const docScope = opts.scope === 'document';
  const maxSeek = opts.maxSeek ?? 0.9;
  const startTimeout = opts.startTimeout ?? 10_000;
  const settleTimeout = opts.settleTimeout ?? 5_000;
  const waitForDocumentIdle = opts.waitForDocumentIdle ?? docScope;
  const label = opts.label ?? opts.selector;

  const waitForStart = async () => {
    await page.waitForFunction(
      (sel) => {
        const el = document.querySelector(sel);
        if (!el || !el.isConnected) return false;
        const cs = getComputedStyle(el);
        return cs.display !== 'none' && cs.visibility !== 'hidden';
      },
      target,
      { timeout: startTimeout },
    );
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
  };

  const beforeFrame = async (i: number, n: number) => {
    const f = (maxSeek * i) / Math.max(1, n - 2);
    await page.evaluate(
      ([sel, useDoc, frac]) => {
        const seen = new Set<Animation>();
        const list: Animation[] = [];
        if (useDoc) {
          for (const a of document.getAnimations()) {
            const eff = a.effect as KeyframeEffect | null;
            if (!eff || eff.getTiming().iterations === Infinity) continue;
            if (eff.target?.closest?.('.cm-cursorLayer')) continue;
            list.push(a);
          }
        } else {
          for (const el of document.querySelectorAll(sel)) {
            for (const a of el.getAnimations({ subtree: true })) list.push(a);
          }
        }
        for (const a of list) {
          if (seen.has(a) || !a.effect) continue;
          seen.add(a);
          const t = a.effect.getComputedTiming();
          const end = Number.isFinite(Number(t.endTime)) ? Number(t.endTime) : Number(t.duration) + Number(t.delay);
          if (Number.isFinite(end) && end > 0) a.currentTime = (frac as number) * end;
        }
      },
      [scope, docScope, f] as const,
    );
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
  };

  const settle = async () => {
    try {
      await page.waitForFunction(
        ([sel, scopeSel, docIdle]) => {
          const el = document.querySelector(sel);
          if (!el || !el.isConnected) return false;
          for (const node of document.querySelectorAll(scopeSel)) {
            for (const a of node.getAnimations({ subtree: true })) {
              if (a.playState !== 'finished') return false;
            }
          }
          if (docIdle) {
            for (const a of document.getAnimations()) {
              const eff = a.effect as KeyframeEffect | null;
              if (eff?.getTiming().iterations === Infinity) continue;
              if (eff?.target?.closest?.('.cm-cursorLayer')) continue;
              if (a.playState === 'running' || a.pending) return false;
            }
          }
          return true;
        },
        [target, scope, waitForDocumentIdle] as const,
        { timeout: settleTimeout },
      );
    } catch (err) {
      const stuck = await page
        .evaluate(() =>
          document.getAnimations().map((a) => {
            const eff = a.effect as KeyframeEffect | null;
            const el = eff?.target as HTMLElement | null;
            const t = eff?.getComputedTiming();
            return `${el?.tagName.toLowerCase() ?? '?'}${el?.dataset?.testid ? `#${el.dataset.testid}` : ''} ${a.playState} duration=${String(t?.duration)} delay=${String(t?.delay)} end=${String(t?.endTime)} time=${String(a.currentTime)}`;
          }),
        )
        .catch(() => [] as string[]);
      throw new Error(
        `${label} never settle; animations present: ${stuck.length ? stuck.join(' | ') : '(none)'}: ${String(err).split('\n')[0]}`,
      );
    }
    await opts.afterSettle?.();
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
  };

  return { playbackRate: 0, intervalMs: 0, waitForStart, beforeFrame, settle };
}

export async function frameStrip(
  page: Page,
  testInfo: TestInfo,
  name: string,
  trigger: () => Promise<unknown>,
  opts: FrameStripOptions = {},
): Promise<FrameStrip> {
  if (await page.evaluate(() => window.__kalemMotion === 'off')) {
    throw new Error("frameStrip needs motion: tag the test or its describe { tag: '@motion' }, or test.use({ motion: 'on' })");
  }
  const { frames: n = 8, intervalMs = 50, columns = 4, tileWidth = 480, playbackRate = 1 } = opts;
  let box: ClipBox | null =
    typeof opts.region === 'function' ? null : (opts.region ?? (opts.clip ? await opts.clip.boundingBox() : null));
  const cdp = playbackRate !== 1 ? await page.context().newCDPSession(page) : null;
  const frames: Buffer[] = [];
  const times: number[] = [];
  let triggered: Promise<unknown> | null = null;
  let triggerSettled = false;

  try {
    if (cdp) {
      await cdp.send('Animation.enable');
      await cdp.send('Animation.setPlaybackRate', { playbackRate });
    }
    const t0 = Date.now();
    triggered = trigger();
    void triggered.catch(() => {});
    if (playbackRate === 0 && opts.waitForStart) {
      await Promise.all([triggered, opts.waitForStart()]);
      triggerSettled = true;
    } else {
      await opts.waitForStart?.();
    }
    if (typeof opts.region === 'function') {
      box = await opts.region();
    }
    const shoot = () =>
      page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css', ...(box ? { clip: box } : {}) });

    for (let i = 0; i < n; i++) {
      if (opts.settle && i === n - 1) {
        if (cdp) await cdp.send('Animation.setPlaybackRate', { playbackRate: 1 });
        await opts.settle();
      } else await opts.beforeFrame?.(i, n);
      const due = t0 + i * intervalMs;
      const wait = due - Date.now();
      if (wait > 0 && !(opts.settle && i === n - 1)) await page.waitForTimeout(wait);
      times.push(Date.now() - t0);
      frames.push(await shoot());
    }
    if (!triggerSettled) {
      await triggered;
      triggerSettled = true;
    }
  } finally {
    if (cdp) {
      await cdp.send('Animation.setPlaybackRate', { playbackRate: 1 }).catch(() => {});
      await cdp.detach().catch(() => {});
    }
  }

  const png = await tile(page, frames, times, columns, tileWidth);
  const path = testInfo.outputPath(`${name}.png`);
  await mkdir(dirname(path), { recursive: true });
  await writeFile(path, png);
  await testInfo.attach(`${name}.png`, { body: png, contentType: 'image/png' });
  return { path, times, frames, region: box };
}

export async function tile(page: Page, frames: Buffer[], times: number[], columns = 4, tileWidth = 480, labels?: string[]): Promise<Buffer> {
  const scratch = await page.context().newPage();
  try {
    const data = await scratch.evaluate(
      async ({ urls, times, columns, tileWidth, labels }) => {
        const imgs = await Promise.all(
          urls.map(async (u) => createImageBitmap(await (await fetch(u)).blob())),
        );
        const scale = tileWidth / imgs[0].width;
        const th = Math.round(imgs[0].height * scale);
        const gap = 4;
        const rows = Math.ceil(imgs.length / columns);
        const c = document.createElement('canvas');
        c.width = columns * tileWidth + (columns + 1) * gap;
        c.height = rows * th + (rows + 1) * gap;
        const ctx = c.getContext('2d')!;
        ctx.fillStyle = '#ff00ff';
        ctx.fillRect(0, 0, c.width, c.height);
        imgs.forEach((img, i) => {
          const x = gap + (i % columns) * (tileWidth + gap);
          const y = gap + Math.floor(i / columns) * (th + gap);
          ctx.drawImage(img, x, y, tileWidth, th);
          const label = labels?.[i] ?? `#${i} +${times[i]}ms`;
          ctx.font = '600 13px monospace';
          ctx.fillStyle = 'rgba(0,0,0,.75)';
          ctx.fillRect(x, y, ctx.measureText(label).width + 10, 20);
          ctx.fillStyle = '#fff';
          ctx.fillText(label, x + 5, y + 14);
        });
        return c.toDataURL('image/png').split(',')[1];
      },
      { urls: frames.map((f) => `data:image/png;base64,${f.toString('base64')}`), times, columns, tileWidth, labels },
    );
    return Buffer.from(data, 'base64');
  } finally {
    await scratch.close();
  }
}

export function distinctFrames(strip: FrameStrip): number {
  return new Set(strip.frames.map((f) => f.toString('base64'))).size;
}

export async function frameContrast(page: Page, frames: Buffer[]): Promise<number[]> {
  const scratch = await page.context().newPage();
  try {
    return await scratch.evaluate(async (urls) => {
      const out: number[] = [];
      for (const u of urls) {
        const img = await createImageBitmap(await (await fetch(u)).blob());
        const c = document.createElement('canvas');
        c.width = 160;
        c.height = Math.max(1, Math.round((img.height / img.width) * 160));
        const ctx = c.getContext('2d')!;
        ctx.drawImage(img, 0, 0, c.width, c.height);
        const d = ctx.getImageData(0, 0, c.width, c.height).data;
        let sum = 0;
        let sq = 0;
        const n = d.length / 4;
        for (let i = 0; i < d.length; i += 4) {
          const y = 0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2];
          sum += y;
          sq += y * y;
        }
        out.push(Math.sqrt(Math.max(0, sq / n - (sum / n) ** 2)));
      }
      return out;
    }, frames.map((f) => `data:image/png;base64,${f.toString('base64')}`));
  } finally {
    await scratch.close();
  }
}

export async function startProbe(page: Page, expr: string): Promise<void> {
  await page.evaluate((src) => {
    const w = window as unknown as { __probe?: { on: boolean; samples: unknown[] } };
    const probe = (w.__probe = { on: true, samples: [] as unknown[] });
    const sample = new Function(`return (${src});`) as () => unknown;
    const tick = () => {
      if (!probe.on) return;
      probe.samples.push(sample());
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }, expr);
}

export async function stopProbe<T>(page: Page): Promise<T[]> {
  return page.evaluate(
    () =>
      new Promise<unknown[]>((done, fail) => {
        const probe = (window as unknown as { __probe?: { on: boolean; samples: unknown[] } }).__probe;
        if (!probe) return done([]);
        const late = setTimeout(() => fail(new Error('stopProbe: no animation frame in 5 s')), 5_000);
        requestAnimationFrame(() => {
          clearTimeout(late);
          probe.on = false;
          done(probe.samples);
        });
      }),
  ) as Promise<T[]>;
}

export async function cropSideBySide(page: Page, parts: { png: Buffer; rect: { x: number; y: number; width: number; height: number }; label: string }[], scale = 2): Promise<Buffer> {
  const scratch = await page.context().newPage();
  try {
    const data = await scratch.evaluate(
      async ({ items, scale }) => {
        const imgs = await Promise.all(items.map(async (it) => createImageBitmap(await (await fetch(it.url)).blob())));
        const gap = 8;
        const w = items.reduce((s, it) => s + it.rect.width * scale, 0) + gap * (items.length + 1);
        const h = Math.max(...items.map((it) => it.rect.height * scale)) + gap * 2;
        const c = document.createElement('canvas');
        c.width = Math.round(w);
        c.height = Math.round(h);
        const ctx = c.getContext('2d')!;
        ctx.fillStyle = '#ff00ff';
        ctx.fillRect(0, 0, c.width, c.height);
        ctx.imageSmoothingQuality = 'high';
        let x = gap;
        items.forEach((it, i) => {
          const r = it.rect;
          ctx.drawImage(imgs[i], r.x, r.y, r.width, r.height, x, gap, r.width * scale, r.height * scale);
          ctx.font = '600 15px monospace';
          ctx.fillStyle = 'rgba(0,0,0,.75)';
          ctx.fillRect(x, gap, ctx.measureText(it.label).width + 12, 22);
          ctx.fillStyle = '#fff';
          ctx.fillText(it.label, x + 6, gap + 16);
          x += r.width * scale + gap;
        });
        return c.toDataURL('image/png').split(',')[1];
      },
      { items: parts.map((p) => ({ url: `data:image/png;base64,${p.png.toString('base64')}`, rect: p.rect, label: p.label })), scale },
    );
    return Buffer.from(data, 'base64');
  } finally {
    await scratch.close();
  }
}
