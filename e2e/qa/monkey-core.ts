import type { Page } from '@playwright/test';

import { expect } from '../fixtures';
import { mock } from '../helpers/ipc';
import { openMobileSettings } from '../helpers/mobile';
import { chooseTheme, openAppearance } from '../helpers/themes';
import { frames, openSettings, ui } from '../helpers/ui';

export interface ViewportPreset {
  label: string;
  width: number;
  height: number;
}

export interface ThemePreset {
  id: string;
  base: 'dark' | 'light';
}

interface StuckOverlay {
  tag: string;
  role: string | null;
  testid: string | null;
  chrome: string | null;
}

interface ClippedControl {
  tag: string;
  testid: string | null;
  left: number;
  right: number;
  viewportWidth: number;
}

interface LayoutHealth {
  scrollWidth: number;
  clientWidth: number;
  deskInert: boolean;
  clipped: ClippedControl[];
}

export interface GuardHandle {
  issues: readonly unknown[];
  summary(): string;
}

type MobileWindow = Window & {
  __kalemAndroidBack?: {
    press: () => boolean;
    isRegistered: () => boolean;
  };
  __kalemOnImeInset?: (imePx: number, nativeResized?: boolean, fullHeightDp?: number) => void;
};

export const THEMES: readonly ThemePreset[] = [
  { id: 'utsuwa-dark', base: 'dark' },
  { id: 'utsuwa-light', base: 'light' },
  { id: 'paper', base: 'light' },
  { id: 'high-contrast', base: 'dark' },
  { id: 'glass', base: 'dark' },
];

export const DESKTOP_VIEWPORTS: readonly ViewportPreset[] = [
  { label: '1440x900', width: 1440, height: 900 },
  { label: '1280x800', width: 1280, height: 800 },
  { label: '1180x800', width: 1180, height: 800 },
  { label: '1024x768', width: 1024, height: 768 },
  { label: '900x700', width: 900, height: 700 },
];

const IPC_ERRORS_KEY = '__kalemMonkeyIpcErrors';

const STUCK_OVERLAY_SELECTOR = [
  '[role="dialog"]',
  '[role="alertdialog"]',
  '[aria-modal="true"]',
  'dialog[open]',
  '[role="menu"]',
  '[data-chrome="sheet"]',
  '[data-chrome="popover"]',
  '[data-chrome="menu"]',
].join(', ');

export function parseEnvInt(name: string, fallback: number, min: number): number {
  const raw = process.env[name]?.trim();
  if (!raw) return fallback;
  if (!/^-?\d+$/.test(raw)) throw new Error(`${name} must be an integer, got "${raw}"`);
  const value = Number.parseInt(raw, 10);
  if (!Number.isSafeInteger(value) || value < min) throw new Error(`${name} must be >= ${min}, got ${value}`);
  return value;
}

export function createRng(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

export function pick<T>(rng: () => number, items: readonly T[]): T {
  return items[Math.floor(rng() * items.length)]!;
}

export function pickWeighted<T extends string>(rng: () => number, weights: readonly { kind: T; weight: number }[]): T {
  const total = weights.reduce((sum, item) => sum + item.weight, 0);
  let target = rng() * total;
  for (const item of weights) {
    target -= item.weight;
    if (target < 0) return item.kind;
  }
  return weights[weights.length - 1]!.kind;
}

export async function installPersistentIpcErrorRecorder(page: Page): Promise<void> {
  await page.addInitScript((storageKey: string) => {
    const recordError = (entry: unknown) => {
      if (!entry || typeof entry !== 'object') return;
      const e = entry as { type?: string; cmd?: string; error?: unknown };
      if (e.type !== 'invoke' || e.error === undefined) return;
      try {
        const raw = window.sessionStorage.getItem(storageKey);
        const list: string[] = raw ? (JSON.parse(raw) as string[]) : [];
        list.push(`${String(e.cmd)} rejected: ${JSON.stringify(e.error)}`);
        window.sessionStorage.setItem(storageKey, JSON.stringify(list));
      } catch {
      }
    };
    const wrapArray = (arr: unknown[]) => {
      const origPush = arr.push.bind(arr);
      arr.push = (...items: unknown[]) => {
        for (const item of items) recordError(item);
        return origPush(...items);
      };
      for (const existing of arr) recordError(existing);
      return arr;
    };
    let backing: unknown[] | undefined;
    Object.defineProperty(window, '__kalemIpcLog', {
      configurable: true,
      get() {
        return backing;
      },
      set(v: unknown) {
        backing = Array.isArray(v) ? wrapArray(v) : undefined;
      },
    });
  }, IPC_ERRORS_KEY);
}

async function readPersistentIpcErrors(page: Page): Promise<string[]> {
  return page.evaluate((storageKey: string) => {
    const raw = window.sessionStorage.getItem(storageKey);
    return raw ? (JSON.parse(raw) as string[]) : [];
  }, IPC_ERRORS_KEY);
}

async function readStuckOverlays(page: Page): Promise<StuckOverlay[]> {
  return page.evaluate((selector) => {
    const found: StuckOverlay[] = [];
    for (const el of document.querySelectorAll<HTMLElement>(selector)) {
      const visible =
        typeof el.checkVisibility === 'function'
          ? el.checkVisibility()
          : getComputedStyle(el).visibility !== 'hidden' && getComputedStyle(el).display !== 'none';
      if (!visible) continue;
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) continue;
      found.push({
        tag: el.tagName.toLowerCase(),
        role: el.getAttribute('role'),
        testid: el.getAttribute('data-testid'),
        chrome: el.getAttribute('data-chrome'),
      });
    }
    return found;
  }, STUCK_OVERLAY_SELECTOR);
}

async function readLayoutHealth(page: Page, checkToolbars = true): Promise<LayoutHealth> {
  return page.evaluate((inspectBars) => {
    const vw = window.innerWidth;
    const clipped: ClippedControl[] = [];
    const isVisible = (el: HTMLElement) =>
      typeof el.checkVisibility === 'function' ? el.checkVisibility() : getComputedStyle(el).display !== 'none';
    const pushIfClipped = (el: HTMLElement, minX: number, maxX: number) => {
      if (!isVisible(el)) return;
      const r = el.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return;
      if (r.left < minX || r.right > maxX) {
        clipped.push({
          tag: el.tagName.toLowerCase(),
          testid: el.getAttribute('data-testid'),
          left: Math.round(r.left),
          right: Math.round(r.right),
          viewportWidth: vw,
        });
      }
    };
    const inspectBar = (bar: HTMLElement) => {
      if (!isVisible(bar)) return;
      const style = getComputedStyle(bar);
      if (style.overflowX === 'auto' || style.overflowX === 'scroll') return;
      const rect = bar.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;
      pushIfClipped(bar, -1, vw + 1);
      const minX = Math.max(-1, rect.left - 1);
      const maxX = Math.min(vw + 1, rect.right + 1);
      for (const ctrl of bar.querySelectorAll<HTMLElement>('button, a, [role="tab"]')) {
        pushIfClipped(ctrl, minX, maxX);
      }
    };
    if (inspectBars) {
      const selector = '[data-testid="app"] [role="toolbar"], [data-testid="app"] [data-testid="desk-bar"]';
      for (const bar of document.querySelectorAll<HTMLElement>(selector)) inspectBar(bar);
    }
    const app = document.querySelector<HTMLElement>('[data-testid="app"]');
    const desk = document.querySelector<HTMLElement>('main.desk');
    const deskInert = Boolean(document.body.hasAttribute('inert') || app?.closest('[inert]') || desk?.closest('[inert]'));
    return {
      scrollWidth: document.documentElement.scrollWidth,
      clientWidth: document.documentElement.clientWidth,
      deskInert,
      clipped,
    };
  }, checkToolbars);
}

export async function assertBaseInvariants(
  page: Page,
  guard: GuardHandle,
  label: string,
  opts: { allowOverflowPx?: number; checkToolbars?: boolean; expectNoOverlays?: boolean; context?: string } = {},
): Promise<void> {
  await frames(page, 2);
  if (guard.issues.length > 0) {
    throw new Error(`Console/runtime guard violation after ${label}:\n${guard.summary()}`);
  }
  const ipcErrors = await readPersistentIpcErrors(page);
  if (ipcErrors.length > 0) {
    throw new Error(`IPC rejection after ${label}:\n  ${ipcErrors.join('\n  ')}`);
  }
  const errorToasts = await page.locator('[data-testid="toast"][data-kind="error"]').allInnerTexts();
  if (errorToasts.length > 0) {
    throw new Error(`Error toast visible after ${label}: ${errorToasts.join(' | ')}`);
  }
  const layout = await readLayoutHealth(page, opts.checkToolbars ?? true);
  const slack = opts.allowOverflowPx ?? 0;
  if (layout.scrollWidth > layout.clientWidth + slack) {
    const ctx = opts.context ? ` (${opts.context})` : '';
    throw new Error(`Horizontal overflow after ${label}${ctx}: scrollWidth=${layout.scrollWidth} > clientWidth=${layout.clientWidth}`);
  }
  if (layout.clipped.length > 0) {
    throw new Error(`Clipped toolbar/control after ${label}: ${JSON.stringify(layout.clipped)}`);
  }
  if (layout.deskInert) {
    throw new Error(`App desk left inert after ${label}`);
  }
  if (opts.expectNoOverlays !== false) {
    const stuck = await readStuckOverlays(page);
    if (stuck.length > 0) {
      throw new Error(`Stuck dialog/popover after ${label}: ${JSON.stringify(stuck)}`);
    }
  }
}

export async function pressAndroidBack(page: Page): Promise<boolean> {
  return page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
}

export async function setMobileImeInset(page: Page, imePx: number, nativeResized = false, fullHeightDp?: number): Promise<void> {
  await page.evaluate(
    ([px, resized, fullH]) => (window as MobileWindow).__kalemOnImeInset?.(px, resized, fullH),
    [imePx, nativeResized, fullHeightDp] as const,
  );
}

export async function dismissMobileOverlays(page: Page, maxPresses = 4): Promise<void> {
  for (let i = 0; i < maxPresses; i++) {
    const stuck = await readStuckOverlays(page);
    if (stuck.length === 0) break;
    if (!(await pressAndroidBack(page))) await page.keyboard.press('Escape');
    await frames(page, 2);
  }
}

export async function switchDesktopTheme(page: Page, target: ThemePreset): Promise<void> {
  const u = ui(page);
  await openSettings(page, 'general');
  await openAppearance(page);
  await chooseTheme(page, target.id);
  await expect(page.locator('html')).toHaveAttribute('data-theme', target.base);
  await page.keyboard.press('Escape');
  await expect(u.settingsSheet).toBeHidden();
}

export async function switchDesktopLocale(page: Page, target: 'en' | 'id'): Promise<void> {
  const u = ui(page);
  await openSettings(page, 'general');
  const radio = u.choice('language', target);
  await radio.scrollIntoViewIfNeeded();
  await radio.check();
  await expect(page.locator('html')).toHaveAttribute('lang', target);
  await page.keyboard.press('Escape');
  await expect(u.settingsSheet).toBeHidden();
}

export async function switchMobileTheme(page: Page, target: ThemePreset): Promise<void> {
  const u = ui(page);
  await openMobileSettings(page, 'general');
  await openAppearance(page);
  await chooseTheme(page, target.id);
  await expect(page.locator('html')).toHaveAttribute('data-theme', target.base);
  await dismissMobileOverlays(page);
  await expect(u.settingsSheet).toBeHidden();
}

export async function switchMobileLocale(page: Page, target: 'en' | 'id'): Promise<void> {
  const u = ui(page);
  await openMobileSettings(page, 'general');
  const radio = u.choice('language', target);
  await radio.scrollIntoViewIfNeeded();
  await radio.check();
  await expect(page.locator('html')).toHaveAttribute('lang', target);
  await dismissMobileOverlays(page);
  await expect(u.settingsSheet).toBeHidden();
}

export async function createComicProject(page: Page, title: string, opts: { android?: boolean } = {}): Promise<void> {
  await page.goto('/');
  if (opts.android) {
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
  }
  const u = ui(page);
  await expect(u.welcome).toBeVisible();
  await page.getByTestId('welcome-template-comic').click();
  await u.welcomeTitle.fill(title);
  await mock.dialog(page, '/home/writer/kalem-projects');
  await u.welcomeCreate.click();
}

export function formatMonkeyReport(
  profile: string,
  seed: number,
  steps: number,
  stats: Record<string, number>,
  replayLog: readonly string[],
): string {
  const summary = Object.entries(stats)
    .map(([k, v]) => `${k}=${v}`)
    .join(', ');
  return [
    `PROFILE=${profile}`,
    `KALEM_MONKEY_SEED=${seed}`,
    `STEPS=${steps}`,
    `Summary: ${summary}`,
    '',
    'Replay log:',
    ...replayLog,
  ].join('\n');
}
