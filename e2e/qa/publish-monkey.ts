import type { Page } from '@playwright/test';

import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect } from '../fixtures';
import { frames, openSample, openSettings, settled, ui } from '../helpers/ui';
import {
  assertBaseInvariants,
  createRng,
  formatMonkeyReport,
  pick,
  pickWeighted,
  switchDesktopLocale,
  switchDesktopTheme,
  THEMES,
  type GuardHandle,
} from './monkey-core';

type PublishAction =
  | 'weekly-drop'
  | 'binder-context'
  | 'book-details'
  | 'takedown-chapter'
  | 'undo-release'
  | 'fault-rebase'
  | 'fault-clash'
  | 'fault-offline'
  | 'studio-handoff'
  | 'settings-tab'
  | 'project-switch-mid-sheet'
  | 'theme'
  | 'locale';

interface PublishMonkeyState {
  signedIn: boolean;
  linked: boolean;
  secondProjectPath: string | null;
  theme: string;
  locale: 'en' | 'id';
  stats: Record<string, number>;
}

const PUBLISH_WEIGHTS: readonly { kind: PublishAction; weight: number }[] = [
  { kind: 'weekly-drop', weight: 16 },
  { kind: 'binder-context', weight: 11 },
  { kind: 'book-details', weight: 9 },
  { kind: 'takedown-chapter', weight: 9 },
  { kind: 'undo-release', weight: 9 },
  { kind: 'fault-rebase', weight: 8 },
  { kind: 'fault-clash', weight: 8 },
  { kind: 'fault-offline', weight: 8 },
  { kind: 'studio-handoff', weight: 7 },
  { kind: 'settings-tab', weight: 7 },
  { kind: 'project-switch-mid-sheet', weight: 6 },
  { kind: 'theme', weight: 4 },
  { kind: 'locale', weight: 4 },
];

async function closePublishSheet(page: Page): Promise<void> {
  const sheet = page.getByTestId('publish-sheet');
  if (!(await sheet.isVisible())) return;
  const confirmCancel = page.getByTestId('confirm-cancel');
  if (await confirmCancel.isVisible()) {
    await confirmCancel.click();
  }
  await page.keyboard.press('Escape');
  if (await sheet.isVisible()) {
    await page.getByTestId('publish-close').click();
  }
  await expect(sheet).toHaveCount(0);
}

async function openPublishViaTitlebarOrCompile(page: Page, linked: boolean): Promise<void> {
  if (linked && (await page.getByTestId('publish-open').isVisible())) {
    await page.getByTestId('publish-open').click();
  } else {
    await page.getByTestId('compile-open').click();
    await expect(page.getByTestId('publish-compile-card')).toBeVisible();
    await page.getByTestId('publish-compile-cta').click();
  }
  await expect(page.getByTestId('publish-sheet')).toBeVisible();
}

async function ensureSignedIn(page: Page, st: PublishMonkeyState): Promise<void> {
  const gate = page.getByTestId('publish-auth-gate');
  if (await gate.isVisible()) {
    await page.getByTestId('publish-signin-browser').click();
    await expect(gate).toHaveCount(0);
    st.signedIn = true;
  }
}

async function runInitialWizardWith409(page: Page, st: PublishMonkeyState, slug: string): Promise<void> {
  await openPublishViaTitlebarOrCompile(page, false);
  await expect(page.getByTestId('publish-auth-gate')).toBeVisible();
  await expect(page.getByTestId('publish-public-notice')).toBeVisible();
  await page.getByTestId('publish-signin-browser').click();
  st.signedIn = true;

  await expect(page.getByTestId('publish-wizard')).toHaveAttribute('data-step', '1');
  await page.getByTestId('publish-wizard-slug').fill('taken-book');
  await page.getByTestId('publish-wizard-title').fill('Lantern Stories');
  await page.getByTestId('publish-wizard-author').fill('Nadia Tan');
  await page.getByTestId('publish-wizard-next-1').click();

  await expect(page.getByTestId('publish-wizard')).toHaveAttribute('data-step', '2');
  const checks = page.getByTestId('publish-wizard-chapters').locator('input[type="checkbox"]');
  const count = await checks.count();
  expect(count).toBeGreaterThanOrEqual(2);
  for (let i = 1; i < count; i++) {
    if (await checks.nth(i).isChecked()) await checks.nth(i).uncheck();
  }
  if (!(await checks.nth(0).isChecked())) await checks.nth(0).check();
  await page.getByTestId('publish-wizard-next-2').click();

  await expect(page.getByTestId('publish-wizard')).toHaveAttribute('data-step', '3');
  await page.getByTestId('publish-wizard-launch').click();

  await expect(page.getByTestId('publish-wizard')).toHaveAttribute('data-step', '1');
  await expect(page.getByTestId('publish-slug-taken')).toBeVisible();
  await page.getByTestId('publish-wizard-slug').fill(slug);
  await page.getByTestId('publish-wizard-next-1').click();
  await expect(checks.nth(0)).toBeChecked();
  await expect(checks.nth(1)).not.toBeChecked();
  await page.getByTestId('publish-wizard-next-2').click();
  await page.getByTestId('publish-wizard-launch').click();

  await expect(page.getByTestId('publish-weekly-drop')).toBeVisible();
  await expect(page.getByTestId('publish-receipt')).toBeVisible();
  await expect(page.getByTestId('publish-open')).toBeVisible();
  await closePublishSheet(page);
  st.linked = true;
  st.stats.wizard409 += 1;
}

async function ensureAtLeastOneSelectableChapter(page: Page): Promise<boolean> {
  const runBtn = page.getByTestId('publish-run-btn');
  if (await runBtn.isEnabled()) return true;
  const editedCb = page.getByTestId('publish-edited-list').locator('input[type="checkbox"]').first();
  if ((await editedCb.count()) > 0 && (await editedCb.isVisible())) {
    await editedCb.check();
    return await runBtn.isEnabled();
  }
  const liveNodes = page.locator('[data-testid="binder-node"]:has([data-cue="live"])');
  const firstLiveId = (await liveNodes.count()) > 0 ? await liveNodes.first().getAttribute('data-node-id') : null;
  if (firstLiveId) {
    await page.evaluate((id) => window.__kalemMock?.publish.markEdited(id), firstLiveId);
    await closePublishSheet(page);
    await openPublishViaTitlebarOrCompile(page, true);
    const nextEdited = page.getByTestId('publish-edited-list').locator('input[type="checkbox"]').first();
    if ((await nextEdited.count()) > 0) await nextEdited.check();
    return await runBtn.isEnabled();
  }
  return false;
}

async function runWeeklyDropAction(page: Page, st: PublishMonkeyState): Promise<string> {
  await openPublishViaTitlebarOrCompile(page, st.linked);
  await ensureSignedIn(page, st);
  const liveNodes = page.locator('[data-testid="binder-node"]:has([data-cue="live"])');
  const firstLiveId = (await liveNodes.count()) > 0 ? await liveNodes.first().getAttribute('data-node-id') : null;
  if (firstLiveId) {
    await page.evaluate((id) => window.__kalemMock?.publish.markEdited(id), firstLiveId);
    await frames(page, 2);
  }
  const ready = await ensureAtLeastOneSelectableChapter(page);
  if (ready) {
    await page.getByTestId('publish-run-btn').click();
    await expect(page.getByTestId('publish-receipt')).toBeVisible();
  }
  await closePublishSheet(page);
  st.stats.weeklyDrops += 1;
  return `weekly-drop published=${ready}`;
}

async function runBinderContextAction(page: Page, rng: () => number, st: PublishMonkeyState): Promise<string> {
  const nodes = page.locator('[data-testid="binder-node"][data-kind="doc"]');
  const count = await nodes.count();
  const idx = Math.floor(rng() * Math.min(count, 4));
  const row = nodes.nth(idx);
  await row.click({ button: 'right' });
  const menu = page.locator('[role="menu"]').first();
  await expect(menu).toBeVisible();

  const updateItem = menu.getByRole('menuitem', {
    name: /Publish chapter|Update live chapter|Terbitkan bab|Perbarui bab tayang/i,
  });
  const takedownItem = menu.getByRole('menuitem', {
    name: /Take chapter offline|Tarik bab dari situs/i,
  });
  if ((await takedownItem.count()) > 0 && rng() < 0.35) {
    await takedownItem.first().click();
    await expect(page.getByTestId('publish-sheet')).toBeVisible();
    const okBtn = page.getByTestId('confirm-ok');
    if (await okBtn.isVisible()) await okBtn.click();
    await closePublishSheet(page);
    st.stats.binderContext += 1;
    return `binder-context takedown idx=${idx}`;
  }
  if ((await updateItem.count()) > 0) {
    await updateItem.first().click();
    await expect(page.getByTestId('publish-sheet')).toBeVisible();
    await ensureSignedIn(page, st);
    await closePublishSheet(page);
    st.stats.binderContext += 1;
    return `binder-context open idx=${idx}`;
  }
  await page.keyboard.press('Escape');
  st.stats.binderContext += 1;
  return `binder-context esc idx=${idx}`;
}

async function runBookDetailsAction(page: Page, st: PublishMonkeyState, step: number): Promise<string> {
  await openPublishViaTitlebarOrCompile(page, st.linked);
  await ensureSignedIn(page, st);
  await page.getByTestId('publish-site-menu-btn').click();
  await expect(page.getByTestId('publish-site-menu')).toBeVisible();
  await page.getByTestId('publish-menu-details').click();
  const details = page.getByTestId('publish-book-details');
  await expect(details).toBeVisible();
  await details.locator('textarea').fill(`Chaos blurb revision ${step}`);
  await details.getByRole('button', { name: /Save|Simpan/i }).click();
  await expect(details).toHaveCount(0);
  await expect(page.getByTestId('publish-weekly-drop')).toBeVisible();
  await closePublishSheet(page);
  st.stats.bookDetails += 1;
  return `book-details saved rev=${step}`;
}

async function runTakedownAction(page: Page, st: PublishMonkeyState): Promise<string> {
  await openPublishViaTitlebarOrCompile(page, st.linked);
  await ensureSignedIn(page, st);
  let takenDown = false;
  const editedTake = page.getByTestId('publish-takedown-edited').first();
  if (await editedTake.isVisible()) {
    await editedTake.click();
    await expect(page.getByTestId('confirm-sheet')).toBeVisible();
    await page.getByTestId('confirm-ok').click();
    await expect(page.getByTestId('confirm-sheet')).toHaveCount(0);
    await expect(page.getByTestId('publish-receipt')).toBeVisible();
    takenDown = true;
  } else {
    const liveDetails = page.getByTestId('publish-live-unchanged');
    if (await liveDetails.isVisible()) {
      await liveDetails.locator('summary').click();
      const btn = page.getByTestId('publish-takedown-chapter').first();
      if (await btn.isVisible()) {
        await btn.click();
        await expect(page.getByTestId('confirm-sheet')).toBeVisible();
        await page.getByTestId('confirm-ok').click();
        await expect(page.getByTestId('confirm-sheet')).toHaveCount(0);
        await expect(page.getByTestId('publish-receipt')).toBeVisible();
        takenDown = true;
      }
    }
  }
  await closePublishSheet(page);
  if (takenDown) st.stats.takedowns += 1;
  return takenDown ? 'takedown chapter ok' : 'takedown chapter skipped (none live)';
}

async function runUndoReleaseAction(page: Page, st: PublishMonkeyState): Promise<string> {
  await openPublishViaTitlebarOrCompile(page, st.linked);
  await ensureSignedIn(page, st);
  if (await ensureAtLeastOneSelectableChapter(page)) {
    await page.getByTestId('publish-run-btn').click();
    await expect(page.getByTestId('publish-receipt')).toBeVisible();
  }
  await page.evaluate(() => window.__kalemMock?.publish.setStudioNodeCount(2, true));
  const undoBtn = page.getByTestId('publish-receipt-undo');
  if (await undoBtn.isVisible()) {
    await undoBtn.click();
  } else {
    await page.getByTestId('publish-site-menu-btn').click();
    const menuUndo = page.getByTestId('publish-menu-undo');
    if (await menuUndo.isEnabled()) {
      await menuUndo.click();
    } else {
      await page.keyboard.press('Escape');
      await closePublishSheet(page);
      return 'undo-release skipped (no prior release)';
    }
  }
  await expect(page.getByTestId('confirm-sheet')).toBeVisible();
  await page.getByTestId('confirm-ok').click();
  await expect(page.getByTestId('publish-rollback-whole-confirm')).toBeVisible();
  await page.getByTestId('publish-rollback-whole-ok').click();
  await expect(page.getByTestId('publish-rollback-whole-confirm')).toHaveCount(0);
  await closePublishSheet(page);
  st.stats.undoCrossSource += 1;
  return 'undo-release rollback_crosses_source confirmed';
}

async function runFaultAction(
  page: Page,
  kind: 'fault-rebase' | 'fault-clash' | 'fault-offline',
  st: PublishMonkeyState,
): Promise<string> {
  await openPublishViaTitlebarOrCompile(page, st.linked);
  await ensureSignedIn(page, st);
  const ready = await ensureAtLeastOneSelectableChapter(page);
  if (!ready) {
    await closePublishSheet(page);
    return `${kind} skipped (no selectable chapter)`;
  }

  if (kind === 'fault-rebase') {
    const before = await page.evaluate(() => window.__kalemMock?.publish.cleanRebaseCount() ?? 0);
    await page.evaluate(() => window.__kalemMock?.publish.setNextRunCleanRebase(true));
    await page.getByTestId('publish-run-btn').click();
    await expect(page.getByTestId('publish-receipt')).toBeVisible();
    const after = await page.evaluate(() => window.__kalemMock?.publish.cleanRebaseCount() ?? 0);
    expect(after).toBe(before + 1);
    await closePublishSheet(page);
    st.stats.cleanRebases += 1;
    return `fault stale_base clean-rebase ok (${before} -> ${after})`;
  }

  if (kind === 'fault-clash') {
    await page.evaluate(() => window.__kalemMock?.publish.setNextRunClash([{ node_id: 'ch_remote', title: 'Remote Chapter' }]));
    await page.getByTestId('publish-run-btn').click();
    await expect(page.getByTestId('publish-clash-view')).toBeVisible();
    await page.getByTestId('publish-clash-refresh').click();
    await expect(page.getByTestId('publish-weekly-drop')).toBeVisible();
    await closePublishSheet(page);
    st.stats.clashes += 1;
    return 'fault stale_base clash + refresh';
  }

  await page.evaluate(() => window.__kalemMock?.publish.setSiteState('unpublished'));
  await page.getByTestId('publish-run-btn').click();
  await expect(page.getByTestId('publish-offline-confirm')).toBeVisible();
  await page.getByTestId('publish-bring-online-btn').click();
  await expect(page.getByTestId('publish-receipt')).toBeVisible();
  await closePublishSheet(page);
  st.stats.offlineGuards += 1;
  return 'fault unpublished offline-guard + bring-online';
}

async function runStudioAndSettingsAction(page: Page, kind: 'studio-handoff' | 'settings-tab', st: PublishMonkeyState): Promise<string> {
  if (kind === 'studio-handoff') {
    await openPublishViaTitlebarOrCompile(page, st.linked);
    await ensureSignedIn(page, st);
    const before = await page.evaluate(() => window.__kalemMock?.publish.studioOpened() ?? 0);
    await page.getByTestId('publish-site-menu-btn').click();
    await page.getByTestId('publish-menu-studio').click();
    await expect.poll(() => page.evaluate(() => window.__kalemMock?.publish.studioOpened() ?? 0)).toBe(before + 1);
    await closePublishSheet(page);
    st.stats.studioHandoffs += 1;
    return `studio-handoff opened=${before + 1}`;
  }

  await openSettings(page, 'general');
  await page.getByTestId('settings-tab-publish').click();
  await expect(page.getByTestId('settings-publish')).toBeVisible();
  await expect(page.getByTestId('publish-sync-comparison')).toBeVisible();
  const signOutBtn = page.getByTestId('publish-settings-signout');
  if (await signOutBtn.isVisible()) {
    await signOutBtn.click();
    st.signedIn = false;
  }
  await page.keyboard.press('Escape');
  await expect(ui(page).settingsSheet).toBeHidden();
  await openPublishViaTitlebarOrCompile(page, st.linked);
  await expect(page.getByTestId('publish-auth-gate')).toBeVisible();
  await page.getByTestId('publish-signin-browser').click();
  await expect(page.getByTestId('publish-auth-gate')).toHaveCount(0);
  st.signedIn = true;
  await closePublishSheet(page);
  st.stats.settingsSignOuts += 1;
  return 'settings-publish sign-out + re-sign-in';
}

async function runProjectSwitchMidSheet(page: Page, st: PublishMonkeyState): Promise<string> {
  await openPublishViaTitlebarOrCompile(page, st.linked);
  await ensureSignedIn(page, st);
  await expect(page.getByTestId('publish-weekly-drop')).toBeVisible();

  const createdPath = await page.evaluate(async (existingPath) => {
    const app = window.__kalemMock!.app;
    if (!existingPath) {
      await app.project.create('/home/writer/kalem-projects/comic-second-book', 'Comic Second Book', 'comic');
      return app.project.info?.root ?? '/home/writer/kalem-projects/comic-second-book';
    }
    await app.project.open(existingPath);
    return existingPath;
  }, st.secondProjectPath);
  st.secondProjectPath = createdPath;

  await expect(page.getByTestId('publish-sheet')).toHaveCount(0);
  await expect(page.getByTestId('publish-open')).toHaveCount(0);
  await expect(page.locator('[data-testid="binder-publish-cue"]')).toHaveCount(0);

  await page.locator('[data-testid="binder-node"][data-kind="doc"]').first().click();
  await expect(page.getByTestId('storyboard-bar')).toBeVisible();
  const beforeStudio = await page.evaluate(() => window.__kalemMock?.publish.studioOpened() ?? 0);
  await page.getByTestId('storyboard-export-btn').click();
  await expect(page.getByTestId('storyboard-studio-btn')).toBeVisible();
  await page.getByTestId('storyboard-studio-btn').click();
  await expect.poll(() => page.evaluate(() => window.__kalemMock?.publish.studioOpened() ?? 0)).toBe(beforeStudio + 1);

  await openPublishViaTitlebarOrCompile(page, false);
  await expect(page.getByTestId('publish-wizard')).toHaveAttribute('data-step', '1');
  await expect(page.getByTestId('publish-wizard-title')).toHaveValue('Comic Second Book');
  await expect(page.getByTestId('publish-weekly-drop')).toHaveCount(0);

  await page.evaluate(async (title) => {
    const app = window.__kalemMock!.app;
    const recent = app.project.recent.find((r) => r.title === title);
    if (!recent) throw new Error(`Recent project not found: ${title}`);
    await app.project.open(recent.path);
  }, SAMPLE_TITLE);

  await expect(page.getByTestId('publish-sheet')).toHaveCount(0);
  await expect(page.getByTestId('publish-open')).toBeVisible();
  await settled(page);
  st.stats.projectSwitches += 1;
  return 'project-switch-mid-sheet verified per-book reset + comic studio menu';
}

function pickNextPublishAction(rng: () => number, st: PublishMonkeyState, step: number, steps: number): PublishAction {
  const remaining = steps - step;
  if (remaining <= 10) {
    if (st.stats.projectSwitches === 0) return 'project-switch-mid-sheet';
    if (st.stats.cleanRebases === 0) return 'fault-rebase';
    if (st.stats.clashes === 0) return 'fault-clash';
    if (st.stats.offlineGuards === 0) return 'fault-offline';
    if (st.stats.undoCrossSource === 0) return 'undo-release';
    if (st.stats.bookDetails === 0) return 'book-details';
    if (st.stats.takedowns === 0) return 'takedown-chapter';
    if (st.stats.binderContext === 0) return 'binder-context';
    if (st.stats.studioHandoffs === 0) return 'studio-handoff';
    if (st.stats.settingsSignOuts === 0) return 'settings-tab';
  }
  return pickWeighted(rng, PUBLISH_WEIGHTS);
}

export async function runDesktopPublishMonkey(
  page: Page,
  guard: GuardHandle,
  seed: number,
  steps: number,
): Promise<{ report: string; summary: string }> {
  const rng = createRng((seed ^ 0x71c94e33) >>> 0);
  const st: PublishMonkeyState = {
    signedIn: false,
    linked: false,
    secondProjectPath: null,
    theme: 'utsuwa-dark',
    locale: 'en',
    stats: {
      wizard409: 0,
      weeklyDrops: 0,
      binderContext: 0,
      bookDetails: 0,
      takedowns: 0,
      undoCrossSource: 0,
      cleanRebases: 0,
      clashes: 0,
      offlineGuards: 0,
      studioHandoffs: 0,
      settingsSignOuts: 0,
      projectSwitches: 0,
      themes: 0,
      locales: 0,
    },
  };
  const replayLog: string[] = [];
  let lastStep = 'bootstrap-publish';

  const record = (idx: number, detail: string) => {
    lastStep = `#${idx} ${detail}`;
    replayLog.push(lastStep);
  };

  try {
    await openSample(page);
    await runInitialWizardWith409(page, st, `lantern-seed-${seed}`);
    record(0, `wizard-409-launch slug="lantern-seed-${seed}"`);
    await assertBaseInvariants(page, guard, lastStep, { context: `publish locale=${st.locale}` });

    for (let step = 1; step <= steps; step++) {
      const action = pickNextPublishAction(rng, st, step, steps);
      let detail = '';
      if (action === 'weekly-drop') detail = await runWeeklyDropAction(page, st);
      else if (action === 'binder-context') detail = await runBinderContextAction(page, rng, st);
      else if (action === 'book-details') detail = await runBookDetailsAction(page, st, step);
      else if (action === 'takedown-chapter') detail = await runTakedownAction(page, st);
      else if (action === 'undo-release') detail = await runUndoReleaseAction(page, st);
      else if (action === 'fault-rebase' || action === 'fault-clash' || action === 'fault-offline') {
        detail = await runFaultAction(page, action, st);
      } else if (action === 'studio-handoff' || action === 'settings-tab') {
        detail = await runStudioAndSettingsAction(page, action, st);
      } else if (action === 'project-switch-mid-sheet') {
        detail = await runProjectSwitchMidSheet(page, st);
      } else if (action === 'theme') {
        const next = pick(rng, THEMES.filter((t) => t.id !== st.theme));
        await switchDesktopTheme(page, next);
        st.theme = next.id;
        st.stats.themes += 1;
        detail = `theme -> ${next.id}`;
      } else {
        const next: 'en' | 'id' = st.locale === 'en' ? 'id' : 'en';
        await switchDesktopLocale(page, next);
        st.locale = next;
        st.stats.locales += 1;
        detail = `locale -> ${next}`;
      }
      record(step, detail);
      await assertBaseInvariants(page, guard, lastStep, { context: `publish locale=${st.locale}` });
    }

    expect(st.stats.wizard409).toBeGreaterThan(0);
    if (steps >= 16) {
      expect(st.stats.cleanRebases).toBeGreaterThan(0);
      expect(st.stats.clashes).toBeGreaterThan(0);
      expect(st.stats.offlineGuards).toBeGreaterThan(0);
      expect(st.stats.undoCrossSource).toBeGreaterThan(0);
      expect(st.stats.projectSwitches).toBeGreaterThan(0);
      expect(st.stats.settingsSignOuts).toBeGreaterThan(0);
    }

    const report = formatMonkeyReport('desktop-publish', seed, steps, st.stats, replayLog);
    return { report, summary: report.split('\n').slice(0, 4).join(' | ') };
  } catch (error) {
    const report = formatMonkeyReport('desktop-publish', seed, steps, st.stats, replayLog);
    const msg = error instanceof Error ? error.message : String(error);
    throw new Error(`Desktop Publish monkey failed at ${lastStep}: ${msg}\n\n${report}`);
  }
}
