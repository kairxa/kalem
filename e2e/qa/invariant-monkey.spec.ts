import type { Page, TestInfo } from '@playwright/test';

import { expect, test } from '../fixtures';
import { mock, nodeIn } from '../helpers/ipc';
import { chooseTheme, openAppearance } from '../helpers/themes';
import { cmDoc, digits, frames, openSample, openScene, openSettings, setCaret, settled, ui } from '../helpers/ui';

type Room = 'write' | 'corkboard' | 'outliner' | 'plot' | 'timeline' | 'codex' | 'history';
type OverlayKind = 'settings-general' | 'settings-help' | 'settings-sync' | 'settings-about' | 'compile' | 'snapshot' | 'codex-create' | 'format-menu';

interface ViewportPreset {
  label: string;
  width: number;
  height: number;
}

interface MonkeyStats {
  rooms: Record<Room, number>;
  proseEdits: number;
  undos: number;
  redos: number;
  themeSwitches: number;
  localeSwitches: number;
  viewportResizes: number;
  overlays: number;
  reloads: number;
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

const ROOMS: readonly Room[] = ['write', 'corkboard', 'outliner', 'plot', 'timeline', 'codex', 'history'];
const SCENE_POOL = ['Platform at Dusk', 'Toko Alat Tulis Kisaragi', 'Cap Pos', 'Kai Returns'] as const;
const WORDS = ['lantern', 'ferry', 'harbour', 'dusk', 'senja', 'pelabuhan', 'ink', 'paper', 'tide', 'station', 'kertas', 'ombak'] as const;
const THEMES: readonly { id: string; base: 'dark' | 'light' }[] = [
  { id: 'utsuwa-dark', base: 'dark' },
  { id: 'utsuwa-light', base: 'light' },
  { id: 'paper', base: 'light' },
];
const VIEWPORTS: readonly ViewportPreset[] = [
  { label: '1440x900', width: 1440, height: 900 },
  { label: '1280x800', width: 1280, height: 800 },
  { label: '1180x800', width: 1180, height: 800 },
  { label: '1024x768', width: 1024, height: 768 },
];
const OVERLAYS: readonly OverlayKind[] = ['settings-general', 'settings-help', 'settings-sync', 'settings-about', 'compile', 'snapshot', 'codex-create', 'format-menu'];
const RELOAD_INTERVAL = 50;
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

function parseEnvInt(name: string, fallback: number, min: number): number {
  const raw = process.env[name]?.trim();
  if (!raw) return fallback;
  if (!/^-?\d+$/.test(raw)) throw new Error(`${name} must be an integer, got "${raw}"`);
  const value = Number.parseInt(raw, 10);
  if (!Number.isSafeInteger(value) || value < min) throw new Error(`${name} must be >= ${min}, got ${value}`);
  return value;
}

function createRng(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

function pick<T>(rng: () => number, items: readonly T[]): T {
  return items[Math.floor(rng() * items.length)]!;
}

function pickWeighted<T extends string>(rng: () => number, weights: readonly { kind: T; weight: number }[]): T {
  const total = weights.reduce((sum, item) => sum + item.weight, 0);
  let target = rng() * total;
  for (const item of weights) {
    target -= item.weight;
    if (target < 0) return item.kind;
  }
  return weights[weights.length - 1]!.kind;
}

function countWordsDelta(baseBody: string, currentBody: string): number {
  const tokens = (s: string) => {
    const t = s.trim();
    return t ? t.split(/\s+/u).length : 0;
  };
  return tokens(currentBody) - tokens(baseBody);
}

async function installPersistentIpcErrorRecorder(page: Page): Promise<void> {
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
      const visible = typeof el.checkVisibility === 'function' ? el.checkVisibility() : getComputedStyle(el).visibility !== 'hidden' && getComputedStyle(el).display !== 'none';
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

async function readLayoutHealth(page: Page): Promise<{
  scrollWidth: number;
  clientWidth: number;
  deskInert: boolean;
  clipped: ClippedControl[];
}> {
  return page.evaluate(() => {
    const vw = window.innerWidth;
    const clipped: ClippedControl[] = [];
    const selector = '[data-testid="app"] [role="toolbar"], [data-testid="app"] [data-testid="desk-bar"]';
    for (const bar of document.querySelectorAll<HTMLElement>(selector)) {
      const visible = typeof bar.checkVisibility === 'function' ? bar.checkVisibility() : getComputedStyle(bar).display !== 'none';
      if (!visible) continue;
      const style = getComputedStyle(bar);
      if (style.overflowX === 'auto' || style.overflowX === 'scroll') continue;
      const rect = bar.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) continue;
      if (rect.left < -1 || rect.right > vw + 1) {
        clipped.push({
          tag: bar.tagName.toLowerCase(),
          testid: bar.getAttribute('data-testid'),
          left: Math.round(rect.left),
          right: Math.round(rect.right),
          viewportWidth: vw,
        });
      }
      for (const ctrl of bar.querySelectorAll<HTMLElement>('button, a, [role="tab"]')) {
        const cVis = typeof ctrl.checkVisibility === 'function' ? ctrl.checkVisibility() : getComputedStyle(ctrl).display !== 'none';
        if (!cVis) continue;
        const cRect = ctrl.getBoundingClientRect();
        if (cRect.width <= 0 || cRect.height <= 0) continue;
        if (cRect.left < Math.max(-1, rect.left - 1) || cRect.right > Math.min(vw + 1, rect.right + 1)) {
          clipped.push({
            tag: ctrl.tagName.toLowerCase(),
            testid: ctrl.getAttribute('data-testid'),
            left: Math.round(cRect.left),
            right: Math.round(cRect.right),
            viewportWidth: vw,
          });
        }
      }
    }
    const app = document.querySelector<HTMLElement>('[data-testid="app"]');
    const desk = document.querySelector<HTMLElement>('main.desk');
    const deskInert = Boolean(
      document.body.hasAttribute('inert') || app?.closest('[inert]') || desk?.closest('[inert]'),
    );
    return {
      scrollWidth: document.documentElement.scrollWidth,
      clientWidth: document.documentElement.clientWidth,
      deskInert,
      clipped,
    };
  });
}

async function enterRoom(page: Page, room: Room, activeScene: string): Promise<void> {
  const u = ui(page);
  if (room === 'write') {
    await page.keyboard.press('Control+1');
    await expect(u.app).toHaveAttribute('data-view', 'write');
    if (!(await u.deskScene.isVisible()) || (await u.sceneTitle.textContent())?.trim() !== activeScene) {
      await u.spineTile('manuscript').click();
      await openScene(page, activeScene);
    }
    await expect(u.editor).toBeVisible();
    return;
  }
  if (room === 'corkboard') {
    await page.keyboard.press('Control+2');
    await expect(u.app).toHaveAttribute('data-view', 'corkboard');
    await expect(u.corkboard).toBeVisible();
    return;
  }
  if (room === 'outliner') {
    await page.keyboard.press('Control+3');
    await expect(u.app).toHaveAttribute('data-view', 'outliner');
    await expect(u.outliner).toBeVisible();
    return;
  }
  if (room === 'history') {
    await page.keyboard.press('Control+4');
    await expect(u.app).toHaveAttribute('data-view', 'history');
    await expect(u.historyView).toBeVisible();
    return;
  }
  if (room === 'plot') {
    await page.keyboard.press('Control+5');
    await expect(u.app).toHaveAttribute('data-view', 'plot');
    await expect(page.getByTestId('plot-view')).toBeVisible();
    return;
  }
  if (room === 'timeline') {
    await page.keyboard.press('Control+Shift+T');
    await expect(u.app).toHaveAttribute('data-view', 'timeline');
    await expect(page.locator('[data-timeline-room]')).toBeVisible();
    return;
  }
  await u.spineCodex.click();
  const browse = page.getByTestId('codex-browse');
  await browse.scrollIntoViewIfNeeded();
  await browse.click();
  await expect(u.app).toHaveAttribute('data-view', 'codex');
  await expect(page.getByTestId('codex-view')).toBeVisible();
}

async function flushAndVerifyReload(
  page: Page,
  activeScene: string,
  expectedBodies: ReadonlyMap<string, string>,
  expectedWordCount: (title: string) => number,
): Promise<{ activeWords: number; verifiedScenes: number }> {
  const u = ui(page);
  await enterRoom(page, 'write', activeScene);
  await page.keyboard.press('Control+s');
  await expect(u.saveState).toHaveAttribute('data-state', 'saved', { timeout: 10_000 });

  const expectedActive = expectedBodies.get(activeScene)!;
  expect(await cmDoc(page), `active editor buffer diverged from oracle for "${activeScene}" before reload`).toBe(expectedActive);
  await expect
    .poll(async () => mock.body(page, activeScene), {
      timeout: 10_000,
      message: `persisted backend body for "${activeScene}" should match independent oracle before reload`,
    })
    .toBe(expectedActive);

  await u.spineTile('manuscript').click();
  const treeBefore = await mock.tree(page);
  for (const [title, expectedBody] of expectedBodies) {
    const body = await mock.body(page, title);
    expect(body, `backend body mismatch vs oracle for "${title}" before reload`).toBe(expectedBody);
    const wantWords = expectedWordCount(title);
    expect(nodeIn(treeBefore, title).counts.words, `backend word count mismatch vs oracle for "${title}" before reload`).toBe(wantWords);
    await expect
      .poll(async () => digits(await u.count(title).textContent()), {
        timeout: 5_000,
        message: `binder word count mismatch vs oracle for "${title}" before reload`,
      })
      .toBe(wantWords);
  }

  await page.reload();
  await expect(u.tree).toBeVisible({ timeout: 15_000 });
  await expect(u.node(activeScene)).toBeVisible({ timeout: 15_000 });
  await settled(page);

  const treeAfter = await mock.tree(page);
  const orderedTitles = [
    ...[...expectedBodies.keys()].filter((title) => title !== activeScene),
    activeScene,
  ];

  for (const title of orderedTitles) {
    const expectedBody = expectedBodies.get(title)!;
    const wantWords = expectedWordCount(title);
    await u.spineTile('manuscript').click();
    await openScene(page, title);
    expect(await cmDoc(page), `prose mismatch vs oracle after reload for "${title}"`).toBe(expectedBody);
    expect(await mock.body(page, title), `backend body mismatch vs oracle after reload for "${title}"`).toBe(expectedBody);
    expect(nodeIn(treeAfter, title).counts.words, `backend word count mismatch vs oracle after reload for "${title}"`).toBe(wantWords);
    expect(digits(await u.count(title).textContent()), `binder word count mismatch vs oracle after reload for "${title}"`).toBe(wantWords);
  }

  return { activeWords: expectedWordCount(activeScene), verifiedScenes: expectedBodies.size };
}

function formatReplayReport(
  seed: number,
  steps: number,
  replayLog: readonly string[],
  stats: MonkeyStats,
): string {
  const roomSummary = ROOMS.map((room) => `${room}=${stats.rooms[room]}`).join(', ');
  return [
    `KALEM_MONKEY_SEED=${seed}`,
    `KALEM_MONKEY_STEPS=${steps}`,
    `Summary: rooms(${roomSummary}), edits=${stats.proseEdits}, undo=${stats.undos}, redo=${stats.redos}, themes=${stats.themeSwitches}, locales=${stats.localeSwitches}, resizes=${stats.viewportResizes}, overlays=${stats.overlays}, reloads=${stats.reloads}`,
    '',
    'Replay log:',
    ...replayLog,
  ].join('\n');
}

test.use({ mockConfig: { reopenAtStart: true } });

test('seeded invariant monkey preserves prose, layout, and modal hygiene across rooms and reloads', async ({ page, guard }, testInfo: TestInfo) => {
  const seed = parseEnvInt('KALEM_MONKEY_SEED', 1337, 0);
  const steps = parseEnvInt('KALEM_MONKEY_STEPS', 180, 1);
  test.setTimeout(Math.max(180_000, steps * 1_000));

  await installPersistentIpcErrorRecorder(page);

  const rng = createRng(seed);
  const replayLog: string[] = [];
  const stats: MonkeyStats = {
    rooms: { write: 0, corkboard: 0, outliner: 0, plot: 0, timeline: 0, codex: 0, history: 0 },
    proseEdits: 0,
    undos: 0,
    redos: 0,
    themeSwitches: 0,
    localeSwitches: 0,
    viewportResizes: 0,
    overlays: 0,
    reloads: 0,
  };

  let currentRoom: Room = 'write';
  let activeScene: string = SCENE_POOL[0];
  let currentTheme = 'utsuwa-dark';
  let currentLocale: 'en' | 'id' = 'en';
  let currentViewport: ViewportPreset = VIEWPORTS[0];
  let lastStepLabel = 'bootstrap';
  const initialBodies = new Map<string, string>();
  const initialWords = new Map<string, number>();
  const expectedBodies = new Map<string, string>();
  let liveUndoStack: string[] = [];
  let liveRedoStack: string[] = [];

  const expectedWordCount = (title: string): number => {
    const baseBody = initialBodies.get(title)!;
    const baseWords = initialWords.get(title)!;
    const currentBody = expectedBodies.get(title)!;
    return baseWords + countWordsDelta(baseBody, currentBody);
  };

  const resetLiveHistory = () => {
    liveUndoStack = [];
    liveRedoStack = [];
  };

  const record = (stepIndex: number, detail: string) => {
    const line = `#${stepIndex} ${detail}`;
    lastStepLabel = line;
    replayLog.push(line);
  };

  const assertInvariants = async (label: string) => {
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

    const layout = await readLayoutHealth(page);
    if (layout.scrollWidth > layout.clientWidth) {
      throw new Error(
        `Horizontal overflow after ${label} (room=${currentRoom}, viewport=${currentViewport.label}, locale=${currentLocale}): scrollWidth=${layout.scrollWidth} > clientWidth=${layout.clientWidth}`,
      );
    }
    if (layout.clipped.length > 0) {
      throw new Error(`Clipped toolbar/control after ${label}: ${JSON.stringify(layout.clipped)}`);
    }
    if (layout.deskInert) {
      throw new Error(`App desk left inert after ${label}`);
    }

    const stuck = await readStuckOverlays(page);
    if (stuck.length > 0) {
      throw new Error(`Stuck dialog/popover after ${label}: ${JSON.stringify(stuck)}`);
    }
  };

  const u = ui(page);
  const actionWeights = [
    { kind: 'room', weight: 24 },
    { kind: 'edit', weight: 24 },
    { kind: 'undo-redo', weight: 12 },
    { kind: 'theme', weight: 8 },
    { kind: 'locale', weight: 8 },
    { kind: 'resize', weight: 10 },
    { kind: 'overlay', weight: 14 },
  ] as const;

  const performEdit = async (step: number, scene: string) => {
    const token = ` m${step}_${pick(rng, WORDS)}`;
    record(step, `edit scene="${scene}" token="${token.trim()}"`);
    if (scene !== activeScene) {
      activeScene = scene;
      resetLiveHistory();
    }
    await enterRoom(page, 'write', activeScene);
    currentRoom = 'write';
    const beforeDoc = await cmDoc(page);
    expect(beforeDoc, `editor buffer before edit diverged from oracle for "${activeScene}"`).toBe(expectedBodies.get(activeScene));
    await setCaret(page, 0);
    await setCaret(page, beforeDoc.length);
    await expect(u.editor).toBeFocused();
    await page.keyboard.type(token);
    const afterDoc = await cmDoc(page);
    const expectedAfter = `${beforeDoc}${token}`;
    expect(afterDoc, `editor buffer after edit diverged from exact expected text in "${activeScene}"`).toBe(expectedAfter);
    liveUndoStack.push(beforeDoc);
    liveRedoStack = [];
    expectedBodies.set(activeScene, expectedAfter);
    if (rng() < 0.35) {
      await page.keyboard.press('Control+s');
      await expect(u.saveState).toHaveAttribute('data-state', 'saved', { timeout: 10_000 });
    }
    stats.proseEdits += 1;
  };

  try {
    await openSample(page);
    const initialTree = await mock.tree(page);
    for (const title of SCENE_POOL) {
      const body = await mock.body(page, title);
      expect(body, `initial mock body missing for "${title}"`).not.toBeNull();
      const words = nodeIn(initialTree, title).counts.words;
      if (body!.trim().length > 0) {
        expect(words, `initial word count should be positive for non-empty "${title}"`).toBeGreaterThan(0);
      } else {
        expect(words, `initial word count should be 0 for empty "${title}"`).toBe(0);
      }
      initialBodies.set(title, body!);
      initialWords.set(title, words);
      expectedBodies.set(title, body!);
    }
    await openScene(page, activeScene);
    expect(await cmDoc(page)).toBe(expectedBodies.get(activeScene));
    stats.rooms.write += 1;
    record(0, `open sample scene="${activeScene}" viewport=${currentViewport.label}`);
    await assertInvariants(lastStepLabel);

    for (let step = 1; step <= steps; step++) {
      const action = pickWeighted(rng, actionWeights);

      if (action === 'room') {
        const nextRoom = pick(rng, ROOMS.filter((r) => r !== currentRoom));
        record(step, `room -> ${nextRoom}`);
        if (currentRoom === 'write' && nextRoom !== 'write') {
          resetLiveHistory();
        }
        await enterRoom(page, nextRoom, activeScene);
        currentRoom = nextRoom;
        stats.rooms[nextRoom] += 1;
      } else if (action === 'edit') {
        const targetScene = rng() < 0.25 ? pick(rng, SCENE_POOL) : activeScene;
        await performEdit(step, targetScene);
      } else if (action === 'undo-redo') {
        const wantRedo = liveRedoStack.length > 0 && rng() < 0.75;
        if (wantRedo) {
          record(step, `redo scene="${activeScene}"`);
          await enterRoom(page, 'write', activeScene);
          currentRoom = 'write';
          const beforeDoc = await cmDoc(page);
          expect(beforeDoc).toBe(expectedBodies.get(activeScene));
          await u.editor.click();
          await page.keyboard.press(process.platform === 'darwin' ? 'Meta+Shift+Z' : 'Control+y');
          const afterDoc = await cmDoc(page);
          const expectedRedo = liveRedoStack.pop()!;
          expect(afterDoc, `redo did not restore expected text in "${activeScene}"`).toBe(expectedRedo);
          liveUndoStack.push(beforeDoc);
          expectedBodies.set(activeScene, afterDoc);
          stats.redos += 1;
        } else if (liveUndoStack.length > 0) {
          record(step, `undo scene="${activeScene}"`);
          await enterRoom(page, 'write', activeScene);
          currentRoom = 'write';
          const beforeDoc = await cmDoc(page);
          expect(beforeDoc).toBe(expectedBodies.get(activeScene));
          await u.editor.click();
          await page.keyboard.press('ControlOrMeta+z');
          const afterDoc = await cmDoc(page);
          const expectedUndo = liveUndoStack.pop()!;
          expect(afterDoc, `undo did not revert to exact previous edit in "${activeScene}"`).toBe(expectedUndo);
          liveRedoStack.push(beforeDoc);
          expectedBodies.set(activeScene, afterDoc);
          stats.undos += 1;
        } else {
          await performEdit(step, activeScene);
        }
      } else if (action === 'theme') {
        const target = pick(rng, THEMES.filter((item) => item.id !== currentTheme));
        record(step, `theme -> ${target.id} (${target.base})`);
        await openSettings(page, 'general');
        await openAppearance(page);
        await chooseTheme(page, target.id);
        await expect(page.locator('html')).toHaveAttribute('data-theme', target.base);
        await page.keyboard.press('Escape');
        await expect(u.settingsSheet).toBeHidden();
        currentTheme = target.id;
        stats.themeSwitches += 1;
      } else if (action === 'locale') {
        const target: 'en' | 'id' = currentLocale === 'en' ? 'id' : 'en';
        record(step, `locale -> ${target}`);
        await openSettings(page, 'general');
        const radio = u.choice('language', target);
        await radio.scrollIntoViewIfNeeded();
        await radio.check();
        await expect(page.locator('html')).toHaveAttribute('lang', target);
        await page.keyboard.press('Escape');
        await expect(u.settingsSheet).toBeHidden();
        currentLocale = target;
        stats.localeSwitches += 1;
      } else if (action === 'resize') {
        const target = pick(rng, VIEWPORTS.filter((preset) => preset.label !== currentViewport.label));
        record(step, `resize -> ${target.label} (room=${currentRoom})`);
        await page.setViewportSize({ width: target.width, height: target.height });
        currentViewport = target;
        stats.viewportResizes += 1;
      } else {
        let overlay = pick(rng, OVERLAYS);
        if ((overlay === 'format-menu' || overlay === 'codex-create') && currentRoom !== 'write') {
          overlay = 'compile';
        }
        record(step, `overlay(${overlay}) + Esc`);
        if (overlay === 'settings-general') {
          await openSettings(page, 'general');
          await page.keyboard.press('Escape');
          await expect(u.settingsSheet).toBeHidden();
        } else if (overlay === 'settings-help') {
          await openSettings(page, 'help');
          await expect(page.getByTestId('help-page')).toBeVisible();
          await page.keyboard.press('Escape');
          await expect(u.settingsSheet).toBeHidden();
        } else if (overlay === 'settings-sync') {
          await openSettings(page, 'sync');
          await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'sync');
          await page.keyboard.press('Escape');
          await expect(u.settingsSheet).toBeHidden();
        } else if (overlay === 'settings-about') {
          await openSettings(page, 'about');
          await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'about');
          await page.keyboard.press('Escape');
          await expect(u.settingsSheet).toBeHidden();
        } else if (overlay === 'compile') {
          await u.compile.open.click();
          await expect(u.compile.sheet).toBeVisible();
          await page.keyboard.press('Escape');
          await expect(u.compile.sheet).toBeHidden();
        } else if (overlay === 'snapshot') {
          await page.keyboard.press('Control+Shift+S');
          await expect(u.snapshotSheet).toBeVisible();
          await page.keyboard.press('Escape');
          await expect(u.snapshotSheet).toBeHidden();
        } else if (overlay === 'codex-create') {
          await enterRoom(page, 'write', activeScene);
          await u.editor.click();
          await page.keyboard.press('Control+Shift+E');
          await expect(u.codexCreate).toBeVisible();
          await page.keyboard.press('Escape');
          await expect(u.codexCreate).toBeHidden();
        } else {
          await enterRoom(page, 'write', activeScene);
          await u.format.menuOpen.click();
          await expect(u.format.menu).toBeVisible();
          await page.keyboard.press('Escape');
          await expect(u.format.menu).toBeHidden();
        }
        if (currentRoom === 'write') {
          await u.editor.click();
          await expect(u.editor).toBeFocused();
        }
        stats.overlays += 1;
      }

      await assertInvariants(lastStepLabel);

      if (step % RELOAD_INTERVAL === 0 && step < steps) {
        const result = await flushAndVerifyReload(page, activeScene, expectedBodies, expectedWordCount);
        resetLiveHistory();
        currentRoom = 'write';
        stats.reloads += 1;
        record(step, `reload-check ok scenes=${result.verifiedScenes} activeWords=${result.activeWords}`);
        await assertInvariants(lastStepLabel);
      }
    }

    const finalReload = await flushAndVerifyReload(page, activeScene, expectedBodies, expectedWordCount);
    resetLiveHistory();
    currentRoom = 'write';
    stats.reloads += 1;
    record(steps + 1, `final-reload-check ok scenes=${finalReload.verifiedScenes} activeWords=${finalReload.activeWords}`);
    await assertInvariants(lastStepLabel);

    for (const room of ROOMS) {
      expect(stats.rooms[room], `expected room "${room}" to be visited`).toBeGreaterThan(0);
    }
    expect(stats.proseEdits, 'expected at least one prose edit').toBeGreaterThan(0);
    expect(stats.undos, 'expected at least one verified undo').toBeGreaterThan(0);
    expect(stats.redos, 'expected at least one verified redo').toBeGreaterThan(0);
    expect(stats.reloads, 'expected at least one reload verification').toBeGreaterThan(0);
    console.log(formatReplayReport(seed, steps, [], stats).split('\n').slice(0, 3).join(' | '));
  } catch (error) {
    const report = formatReplayReport(seed, steps, replayLog, stats);
    const message = error instanceof Error ? error.message : String(error);
    throw new Error(`Invariant monkey failed at ${lastStepLabel}: ${message}\n\n${report}`);
  } finally {
    const report = formatReplayReport(seed, steps, replayLog, stats);
    await testInfo.attach('monkey-replay.txt', { body: report, contentType: 'text/plain' });
  }
});
