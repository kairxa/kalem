import type { Page, TestInfo } from '@playwright/test';

import { expect, test } from '../fixtures';
import { mock, nodeIn } from '../helpers/ipc';
import { openMobileContents, openMobileSample, openMobileScene, openMobileSettings } from '../helpers/mobile';
import { chooseTheme, openAppearance } from '../helpers/themes';
import { cmDoc, digits, frames, openNames, openSample, openScene, openSettings, openWriting, setCaret, settled, ui } from '../helpers/ui';

type Room = 'write' | 'corkboard' | 'outliner' | 'plot' | 'plan' | 'timeline' | 'codex' | 'history' | 'names';
type OverlayKind =
  | 'settings-general'
  | 'settings-writing'
  | 'settings-help'
  | 'settings-sync'
  | 'settings-about'
  | 'compile'
  | 'snapshot'
  | 'codex-create'
  | 'format-menu'
  | 'thesaurus'
  | 'timeline-calendar'
  | 'timeline-guide';

type PhoneOverlayKind = 'settings-general' | 'settings-writing' | 'settings-help' | 'settings-about' | 'snapshot';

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

type MobileWindow = Window & {
  __kalemAndroidBack?: {
    press: () => boolean;
    isRegistered: () => boolean;
  };
};

const ROOMS: readonly Room[] = ['write', 'corkboard', 'outliner', 'plot', 'plan', 'timeline', 'codex', 'history', 'names'];
const SCENE_POOL = ['Platform at Dusk', 'Toko Alat Tulis Kisaragi', 'Cap Pos', 'Kai Returns'] as const;
const WORDS_EN = ['lantern', 'ferry', 'harbour', 'dusk', 'ink', 'paper', 'tide', 'station', 'quiet'] as const;
const WORDS_ID = ['senja', 'pelabuhan', 'menatap', 'sunyi', 'kertas', 'ombak', 'dirumah', 'resiko', 'pelan-pelan'] as const;
const THEMES: readonly { id: string; base: 'dark' | 'light' }[] = [
  { id: 'utsuwa-dark', base: 'dark' },
  { id: 'utsuwa-light', base: 'light' },
  { id: 'paper', base: 'light' },
  { id: 'high-contrast', base: 'dark' },
  { id: 'glass', base: 'dark' },
];
const VIEWPORTS: readonly ViewportPreset[] = [
  { label: '1440x900', width: 1440, height: 900 },
  { label: '1280x800', width: 1280, height: 800 },
  { label: '1180x800', width: 1180, height: 800 },
  { label: '1024x768', width: 1024, height: 768 },
  { label: '900x700', width: 900, height: 700 },
];
const PHONE_VIEWPORTS: readonly ViewportPreset[] = [
  { label: '412x839', width: 412, height: 839 },
  { label: '360x740', width: 360, height: 740 },
];
const OVERLAYS: readonly OverlayKind[] = [
  'settings-general',
  'settings-writing',
  'settings-help',
  'settings-sync',
  'settings-about',
  'compile',
  'snapshot',
  'codex-create',
  'format-menu',
  'thesaurus',
  'timeline-calendar',
  'timeline-guide',
];
const PHONE_OVERLAYS: readonly PhoneOverlayKind[] = ['settings-general', 'settings-writing', 'settings-help', 'settings-about', 'snapshot'];
const RELOAD_INTERVAL = 50;
const PHONE_RELOAD_INTERVAL = 40;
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

async function enterRoom(page: Page, room: Room, activeScene: string, rng: () => number): Promise<void> {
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
    const grid = page.getByTestId('plot-grid');
    if (await grid.isVisible()) {
      await grid.evaluate((el, offset) => {
        el.scrollLeft = offset;
      }, Math.floor(rng() * 320));
      const firstCard = page.getByTestId('plot-card').first();
      if (await firstCard.isVisible()) {
        await firstCard.click();
      }
    }
    return;
  }
  if (room === 'plan') {
    await page.keyboard.press('Control+5');
    await expect(page.getByTestId('plot-view')).toBeVisible();
    await page.getByTestId('plot-plan').click();
    await expect(u.app).toHaveAttribute('data-view', 'plan');
    await expect(page.getByTestId('plan-view')).toBeVisible();
    const stepNo = 1 + Math.floor(rng() * 7);
    const stepBtn = page.locator(`[data-testid="plan-step"][data-step="${stepNo}"]`);
    if (await stepBtn.isVisible()) {
      await stepBtn.click();
      await expect(page.getByTestId('plan-panel')).toHaveAttribute('data-step', String(stepNo));
    }
    return;
  }
  if (room === 'timeline') {
    await page.keyboard.press('Control+Shift+T');
    await expect(u.app).toHaveAttribute('data-view', 'timeline');
    await expect(page.locator('[data-timeline-room]')).toBeVisible();
    const drawerToggle = pick(rng, ['timeline-filter-toggle', 'timeline-unscheduled-toggle', 'timeline-add-toggle'] as const);
    const btn = page.getByTestId(drawerToggle);
    if (await btn.isVisible()) {
      await btn.click();
      await frames(page, 2);
      await page.keyboard.press('Escape');
    }
    return;
  }
  if (room === 'names') {
    await openNames(page);
    await expect(u.app).toHaveAttribute('data-view', 'names');
    await expect(page.getByTestId('names-view')).toBeVisible();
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
  rng: () => number,
): Promise<{ activeWords: number; verifiedScenes: number }> {
  const u = ui(page);
  await enterRoom(page, 'write', activeScene, rng);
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
  label: string,
  seed: number,
  steps: number,
  replayLog: readonly string[],
  stats: MonkeyStats,
): string {
  const roomSummary = ROOMS.map((room) => `${room}=${stats.rooms[room]}`).join(', ');
  return [
    `PROFILE=${label}`,
    `KALEM_MONKEY_SEED=${seed}`,
    `KALEM_MONKEY_STEPS=${steps}`,
    `Summary: rooms(${roomSummary}), edits=${stats.proseEdits}, undo=${stats.undos}, redo=${stats.redos}, themes=${stats.themeSwitches}, locales=${stats.localeSwitches}, resizes=${stats.viewportResizes}, overlays=${stats.overlays}, reloads=${stats.reloads}`,
    '',
    'Replay log:',
    ...replayLog,
  ].join('\n');
}

test.describe('Desktop seeded invariant monkey', () => {
  test.use({
    mockConfig: {
      reopenAtStart: true,
      packs: { installed: ['en-thesaurus', 'en-grammar', 'id-thesaurus', 'id-grammar'] },
      settings: { grammarEnabled: true },
    },
  });

  test('preserves prose, layout, writing packs, and modal hygiene across rooms and reloads', async ({ page, guard }, testInfo: TestInfo) => {
    const seed = parseEnvInt('KALEM_MONKEY_SEED', 1337, 0);
    const steps = parseEnvInt('KALEM_MONKEY_STEPS', 180, 1);
    test.setTimeout(Math.max(240_000, steps * 1_500));

    await installPersistentIpcErrorRecorder(page);

    const rng = createRng(seed);
    const replayLog: string[] = [];
    const stats: MonkeyStats = {
      rooms: { write: 0, corkboard: 0, outliner: 0, plot: 0, plan: 0, timeline: 0, codex: 0, history: 0, names: 0 },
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
      { kind: 'room', weight: 25 },
      { kind: 'edit', weight: 22 },
      { kind: 'undo-redo', weight: 14 },
      { kind: 'theme', weight: 8 },
      { kind: 'locale', weight: 7 },
      { kind: 'resize', weight: 9 },
      { kind: 'overlay', weight: 15 },
    ] as const;

    const performEdit = async (step: number, scene: string) => {
      const wordPool = currentLocale === 'id' ? WORDS_ID : WORDS_EN;
      const word = pick(rng, wordPool);
      const token = rng() < 0.3 ? ` ${word}` : ` m${step}_${word}`;
      record(step, `edit scene="${scene}" locale=${currentLocale} token="${token.trim()}"`);
      if (scene !== activeScene) {
        activeScene = scene;
        resetLiveHistory();
      }
      await enterRoom(page, 'write', activeScene, rng);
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
        const action =
          stats.redos === 0 && liveRedoStack.length > 0 && currentRoom === 'write'
            ? 'undo-redo'
            : pickWeighted(rng, actionWeights);

        if (action === 'room') {
          const unvisited = ROOMS.filter((r) => stats.rooms[r] === 0 && r !== currentRoom);
          const nextRoom =
            unvisited.length > 0 && step >= steps - unvisited.length - 8
              ? unvisited[0]!
              : pick(rng, ROOMS.filter((r) => r !== currentRoom));
          record(step, `room -> ${nextRoom}`);
          if (currentRoom === 'write' && nextRoom !== 'write') {
            resetLiveHistory();
          }
          await enterRoom(page, nextRoom, activeScene, rng);
          currentRoom = nextRoom;
          stats.rooms[nextRoom] += 1;
        } else if (action === 'edit') {
          const targetScene = rng() < 0.25 ? pick(rng, SCENE_POOL) : activeScene;
          await performEdit(step, targetScene);
        } else if (action === 'undo-redo') {
          const wantRedo = liveRedoStack.length > 0 && (stats.redos === 0 || rng() < 0.75);
          if (wantRedo) {
            record(step, `redo scene="${activeScene}"`);
            await enterRoom(page, 'write', activeScene, rng);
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
            await enterRoom(page, 'write', activeScene, rng);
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
          if ((overlay === 'format-menu' || overlay === 'codex-create' || overlay === 'thesaurus') && currentRoom !== 'write') {
            overlay = 'compile';
          }
          if ((overlay === 'timeline-calendar' || overlay === 'timeline-guide') && currentRoom !== 'timeline') {
            overlay = 'settings-writing';
          }
          record(step, `overlay(${overlay}) + Esc`);
          if (overlay === 'settings-general') {
            await openSettings(page, 'general');
            await page.keyboard.press('Escape');
            await expect(u.settingsSheet).toBeHidden();
          } else if (overlay === 'settings-writing') {
            await openWriting(page);
            await expect(page.getByTestId('pack-row-id-thesaurus')).toHaveAttribute('data-state', 'installed');
            await expect(page.getByTestId('pack-row-id-grammar')).toHaveAttribute('data-state', 'installed');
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
            await enterRoom(page, 'write', activeScene, rng);
            await u.editor.click();
            await page.keyboard.press('Control+Shift+E');
            await expect(u.codexCreate).toBeVisible();
            await page.keyboard.press('Escape');
            await expect(u.codexCreate).toBeHidden();
          } else if (overlay === 'thesaurus') {
            await enterRoom(page, 'write', activeScene, rng);
            const doc = await cmDoc(page);
            const anchor = Math.min(Math.max(1, Math.floor(doc.length / 3)), Math.max(0, doc.length - 1));
            await setCaret(page, anchor);
            await page.keyboard.press('Shift+F7');
            await expect(page.getByTestId('thesaurus-popover')).toBeVisible();
            await page.keyboard.press('Escape');
            await expect(page.getByTestId('thesaurus-popover')).toHaveCount(0);
          } else if (overlay === 'timeline-calendar') {
            await page.getByTestId('timeline-cal-trigger').click();
            await expect(page.locator('[role="dialog"]').first()).toBeVisible();
            await page.keyboard.press('Escape');
          } else if (overlay === 'timeline-guide') {
            await page.getByTestId('timeline-guide-toggle').click();
            await expect(page.locator('[role="dialog"]').first()).toBeVisible();
            await page.keyboard.press('Escape');
          } else {
            await enterRoom(page, 'write', activeScene, rng);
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
          const result = await flushAndVerifyReload(page, activeScene, expectedBodies, expectedWordCount, rng);
          resetLiveHistory();
          currentRoom = 'write';
          stats.reloads += 1;
          record(step, `reload-check ok scenes=${result.verifiedScenes} activeWords=${result.activeWords}`);
          await assertInvariants(lastStepLabel);
        }
      }

      const finalReload = await flushAndVerifyReload(page, activeScene, expectedBodies, expectedWordCount, rng);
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
      console.log(formatReplayReport('desktop', seed, steps, [], stats).split('\n').slice(0, 4).join(' | '));
    } catch (error) {
      const report = formatReplayReport('desktop', seed, steps, replayLog, stats);
      const message = error instanceof Error ? error.message : String(error);
      throw new Error(`Desktop invariant monkey failed at ${lastStepLabel}: ${message}\n\n${report}`);
    } finally {
      const report = formatReplayReport('desktop', seed, steps, replayLog, stats);
      await testInfo.attach('monkey-replay-desktop.txt', { body: report, contentType: 'text/plain' });
    }
  });
});

test.describe('Android phone seeded invariant monkey', () => {
  test.use({
    viewport: { width: 412, height: 839 },
    userAgent: 'Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36',
    hasTouch: true,
    isMobile: true,
    mockConfig: {
      reopenAtStart: true,
      packs: { installed: ['en-thesaurus', 'en-grammar', 'id-thesaurus', 'id-grammar'] },
      settings: { grammarEnabled: true },
    },
  });

  test('preserves prose, phone room parity, and layout across rooms and reloads', async ({ page, guard }, testInfo: TestInfo) => {
    const seed = parseEnvInt('KALEM_MONKEY_SEED', 1337, 0);
    const steps = parseEnvInt('KALEM_PHONE_MONKEY_STEPS', 80, 1);
    test.setTimeout(Math.max(180_000, steps * 2_000));

    await installPersistentIpcErrorRecorder(page);

    const rng = createRng((seed ^ 0x9e3779b9) >>> 0);
    const replayLog: string[] = [];
    const stats: MonkeyStats = {
      rooms: { write: 0, corkboard: 0, outliner: 0, plot: 0, plan: 0, timeline: 0, codex: 0, history: 0, names: 0 },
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
    let currentViewport: ViewportPreset = PHONE_VIEWPORTS[0];
    let lastStepLabel = 'bootstrap-phone';
    const initialBodies = new Map<string, string>();
    const initialWords = new Map<string, number>();
    const expectedBodies = new Map<string, string>();

    const expectedWordCount = (title: string): number => {
      const baseBody = initialBodies.get(title)!;
      const baseWords = initialWords.get(title)!;
      const currentBody = expectedBodies.get(title)!;
      return baseWords + countWordsDelta(baseBody, currentBody);
    };

    const record = (stepIndex: number, detail: string) => {
      const line = `#${stepIndex} ${detail}`;
      lastStepLabel = line;
      replayLog.push(line);
    };

    const pressAndroidBack = async () =>
      page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);

    const dismissPhoneOverlays = async () => {
      for (let i = 0; i < 3; i++) {
        const stuck = await readStuckOverlays(page);
        if (stuck.length === 0) break;
        if (!(await pressAndroidBack())) await page.keyboard.press('Escape');
        await frames(page, 2);
      }
    };

    const assertPhoneInvariants = async (label: string) => {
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
      const deadEnds = await page.getByTestId('mobile-not-yet').count();
      if (deadEnds > 0) {
        throw new Error(`Desktop-only dead end (mobile-not-yet) rendered after ${label} in room=${currentRoom}`);
      }
      const overflow = await page.evaluate(() => ({
        scrollWidth: document.documentElement.scrollWidth,
        clientWidth: document.documentElement.clientWidth,
        deskInert: Boolean(document.body.hasAttribute('inert') || document.querySelector('[data-testid="app"]')?.closest('[inert]')),
      }));
      if (overflow.scrollWidth > overflow.clientWidth + 1) {
        throw new Error(
          `Phone horizontal overflow after ${label} (room=${currentRoom}, viewport=${currentViewport.label}, locale=${currentLocale}): scrollWidth=${overflow.scrollWidth} > clientWidth=${overflow.clientWidth}`,
        );
      }
      if (overflow.deskInert) {
        throw new Error(`Phone app left inert after ${label}`);
      }
      const stuck = await readStuckOverlays(page);
      if (stuck.length > 0) {
        throw new Error(`Phone stuck dialog/popover after ${label}: ${JSON.stringify(stuck)}`);
      }
    };

    const u = ui(page);

    const enterPhoneRoom = async (room: Room) => {
      if (room === 'write') {
        await openMobileScene(page, activeScene);
        await expect(u.app).toHaveAttribute('data-view', 'write');
        return;
      }
      if (room === 'timeline') {
        await page.getByTestId('mobile-timeline-toggle').click();
        await expect(u.app).toHaveAttribute('data-view', 'timeline');
        await expect(page.locator('[data-timeline-room]')).toBeVisible();
        return;
      }
      await openMobileContents(page);
      if (room === 'corkboard') {
        await page.getByTestId('mobile-view-row').getByTestId('view-tab-corkboard').click();
        await expect(u.corkboard).toBeVisible();
        return;
      }
      if (room === 'outliner') {
        await page.getByTestId('mobile-view-row').getByTestId('view-tab-outliner').click();
        await expect(page.getByTestId('outliner-mobile-list')).toBeVisible();
        return;
      }
      if (room === 'plot') {
        await page.getByTestId('mobile-view-row').getByTestId('view-tab-plot').click();
        await expect(page.getByTestId('plot-phone')).toBeVisible();
        await expect(page.getByTestId('plot-grid')).toHaveCount(0);
        const synToggle = page.getByTestId('plot-synopses');
        if (await synToggle.isVisible()) await synToggle.click();
        return;
      }
      if (room === 'plan') {
        await page.getByTestId('mobile-view-row').getByTestId('view-tab-plan').click();
        await expect(page.getByTestId('plan-view')).toBeVisible();
        const stepNo = 1 + Math.floor(rng() * 7);
        await page.locator(`[data-testid="plan-step"][data-step="${stepNo}"]`).click();
        await expect(page.getByTestId('plan-panel')).toHaveAttribute('data-step', String(stepNo));
        return;
      }
      if (room === 'history') {
        await page.getByTestId('mobile-view-row').getByTestId('view-tab-history').click();
        await expect(u.historyView).toBeVisible();
        const tab = pick(rng, ['history-tab-versions', 'history-tab-writing', 'history-tab-conflicts'] as const);
        await page.getByTestId(tab).click();
        return;
      }
      if (room === 'names') {
        await page.getByTestId('names-open').click();
        await expect(page.getByTestId('names-view')).toBeVisible();
        const star = page.getByTestId('name-row').first().getByTestId('name-star');
        if (await star.isVisible()) await star.click();
        return;
      }
      const browse = page.getByTestId('codex-browse');
      await browse.scrollIntoViewIfNeeded();
      await browse.click();
      await expect(page.getByTestId('codex-view')).toBeVisible();
    };

    const flushAndVerifyPhoneReload = async () => {
      await enterPhoneRoom('write');
      await page.keyboard.press('Control+s');
      await expect(u.saveState).toHaveAttribute('data-state', 'saved', { timeout: 10_000 });
      for (const [title, expectedBody] of expectedBodies) {
        await expect
          .poll(async () => mock.body(page, title), { timeout: 10_000 })
          .toBe(expectedBody);
      }
      await page.reload();
      await expect(page.getByTestId('mobile-spine')).toBeVisible({ timeout: 15_000 });
      await settled(page);
      const treeAfter = await mock.tree(page);
      for (const [title, expectedBody] of expectedBodies) {
        expect(await mock.body(page, title), `phone backend body mismatch after reload for "${title}"`).toBe(expectedBody);
        expect(nodeIn(treeAfter, title).counts.words, `phone word count mismatch after reload for "${title}"`).toBe(expectedWordCount(title));
      }
      await openMobileScene(page, activeScene);
      expect(await cmDoc(page), `phone editor prose mismatch after reload for "${activeScene}"`).toBe(expectedBodies.get(activeScene));
      currentRoom = 'write';
    };

    const actionWeights = [
      { kind: 'room', weight: 38 },
      { kind: 'edit', weight: 22 },
      { kind: 'theme', weight: 10 },
      { kind: 'locale', weight: 10 },
      { kind: 'resize', weight: 8 },
      { kind: 'overlay', weight: 12 },
    ] as const;

    try {
      await openMobileSample(page);
      await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
      const initialTree = await mock.tree(page);
      for (const title of SCENE_POOL) {
        const body = await mock.body(page, title);
        expect(body).not.toBeNull();
        initialBodies.set(title, body!);
        initialWords.set(title, nodeIn(initialTree, title).counts.words);
        expectedBodies.set(title, body!);
      }
      await openMobileScene(page, activeScene);
      stats.rooms.write += 1;
      record(0, `open phone sample scene="${activeScene}" viewport=${currentViewport.label}`);
      await assertPhoneInvariants(lastStepLabel);

      for (let step = 1; step <= steps; step++) {
        const action = pickWeighted(rng, actionWeights);
        if (action === 'room') {
          const unvisited = ROOMS.filter((r) => stats.rooms[r] === 0 && r !== currentRoom);
          const nextRoom = unvisited.length > 0 && step >= steps - unvisited.length - 4 ? unvisited[0]! : pick(rng, ROOMS.filter((r) => r !== currentRoom));
          record(step, `phone room -> ${nextRoom}`);
          await enterPhoneRoom(nextRoom);
          currentRoom = nextRoom;
          stats.rooms[nextRoom] += 1;
        } else if (action === 'edit') {
          const targetScene = rng() < 0.25 ? pick(rng, SCENE_POOL) : activeScene;
          activeScene = targetScene;
          const word = pick(rng, currentLocale === 'id' ? WORDS_ID : WORDS_EN);
          const token = ` p${step}_${word}`;
          record(step, `phone edit scene="${activeScene}" locale=${currentLocale} token="${token.trim()}"`);
          await enterPhoneRoom('write');
          currentRoom = 'write';
          const beforeDoc = await cmDoc(page);
          expect(beforeDoc).toBe(expectedBodies.get(activeScene));
          await setCaret(page, beforeDoc.length);
          await page.keyboard.type(token);
          const expectedAfter = `${beforeDoc}${token}`;
          expect(await cmDoc(page)).toBe(expectedAfter);
          expectedBodies.set(activeScene, expectedAfter);
          stats.proseEdits += 1;
        } else if (action === 'theme') {
          const target = pick(rng, THEMES.filter((item) => item.id !== currentTheme));
          record(step, `phone theme -> ${target.id}`);
          await openMobileSettings(page, 'general');
          await openAppearance(page);
          await chooseTheme(page, target.id);
          await expect(page.locator('html')).toHaveAttribute('data-theme', target.base);
          await dismissPhoneOverlays();
          await expect(u.settingsSheet).toBeHidden();
          currentTheme = target.id;
          stats.themeSwitches += 1;
        } else if (action === 'locale') {
          const target: 'en' | 'id' = currentLocale === 'en' ? 'id' : 'en';
          record(step, `phone locale -> ${target}`);
          await openMobileSettings(page, 'general');
          const radio = u.choice('language', target);
          await radio.scrollIntoViewIfNeeded();
          await radio.check();
          await expect(page.locator('html')).toHaveAttribute('lang', target);
          await dismissPhoneOverlays();
          await expect(u.settingsSheet).toBeHidden();
          currentLocale = target;
          stats.localeSwitches += 1;
        } else if (action === 'resize') {
          const target = pick(rng, PHONE_VIEWPORTS.filter((p) => p.label !== currentViewport.label));
          record(step, `phone resize -> ${target.label}`);
          await page.setViewportSize({ width: target.width, height: target.height });
          currentViewport = target;
          stats.viewportResizes += 1;
        } else {
          const overlay = pick(rng, PHONE_OVERLAYS);
          record(step, `phone overlay(${overlay}) + Back/Esc`);
          if (overlay === 'snapshot') {
            await openMobileContents(page);
            await page.getByTestId('mobile-snapshot-open').click();
            await expect(u.snapshotSheet).toBeVisible();
            await dismissPhoneOverlays();
            await expect(u.snapshotSheet).toBeHidden();
          } else {
            const tab = overlay === 'settings-writing' ? 'general' : (overlay.replace('settings-', '') as 'general' | 'help' | 'about');
            await openMobileSettings(page, tab);
            if (overlay === 'settings-writing') {
              await u.settingsWriting.scrollIntoViewIfNeeded();
              await expect(page.getByTestId('pack-row-id-thesaurus')).toHaveAttribute('data-state', 'installed');
            }
            await dismissPhoneOverlays();
            await expect(u.settingsSheet).toBeHidden();
          }
          stats.overlays += 1;
        }

        await assertPhoneInvariants(lastStepLabel);

        if (step % PHONE_RELOAD_INTERVAL === 0 && step < steps) {
          await flushAndVerifyPhoneReload();
          stats.reloads += 1;
          record(step, 'phone reload-check ok');
          await assertPhoneInvariants(lastStepLabel);
        }
      }

      await flushAndVerifyPhoneReload();
      stats.reloads += 1;
      record(steps + 1, 'phone final-reload-check ok');
      await assertPhoneInvariants(lastStepLabel);

      for (const room of ROOMS) {
        expect(stats.rooms[room], `expected phone room "${room}" to be visited`).toBeGreaterThan(0);
      }
      expect(stats.proseEdits, 'expected at least one phone prose edit').toBeGreaterThan(0);
      expect(stats.reloads, 'expected at least one phone reload verification').toBeGreaterThan(0);
      console.log(formatReplayReport('phone', seed, steps, [], stats).split('\n').slice(0, 4).join(' | '));
    } catch (error) {
      const report = formatReplayReport('phone', seed, steps, replayLog, stats);
      const message = error instanceof Error ? error.message : String(error);
      throw new Error(`Phone invariant monkey failed at ${lastStepLabel}: ${message}\n\n${report}`);
    } finally {
      const report = formatReplayReport('phone', seed, steps, replayLog, stats);
      await testInfo.attach('monkey-replay-phone.txt', { body: report, contentType: 'text/plain' });
    }
  });
});
