import { expect, test } from '../fixtures';
import { ipcCalls, mock } from '../helpers/ipc';
import { openSample, ui } from '../helpers/ui';

test.describe('Publish capability off (default)', () => {
  test('renders no Publish titlebar button, compile card, settings tab, or help entries', async ({ page }) => {
    const u = await openSample(page);
    await expect(page.getByTestId('publish-open')).toHaveCount(0);

    await page.getByTestId('compile-open').click();
    await expect(page.getByTestId('compile-sheet')).toBeVisible();
    await expect(page.getByTestId('publish-compile-card')).toHaveCount(0);
    await page.getByTestId('compile-close').click();

    await u.settingsOpen.click();
    await expect(u.settingsSheet).toBeVisible();
    await expect(page.getByTestId('settings-tab-publish')).toHaveCount(0);
    await page.getByTestId('settings-tab-help').click();
    await expect(page.locator('[data-testid="help-entry"][data-slug^="publish-"]')).toHaveCount(0);
    expect(await ipcCalls(page, 'publish_status')).toHaveLength(0);
  });
});

test.describe('Publish capability on: wizard, weekly drop, undo, clash, offline, settings', () => {
  test.use({
    mockConfig: {
      capabilities: { publish: true },
      publish: {
        signedIn: false,
        syncSignedIn: true,
        takenSlugs: ['taken-book'],
      },
    },
  });

  test('walks through Compile discovery, auth gate, 409 slug_taken preservation, launch, weekly drop, undo, clash, and offline confirm', async ({ page }) => {
    await openSample(page);

    await expect(page.getByTestId('publish-open')).toHaveCount(0);
    await page.getByTestId('compile-open').click();
    await expect(page.getByTestId('publish-compile-card')).toBeVisible();
    await page.getByTestId('publish-compile-cta').click();

    await expect(page.getByTestId('publish-sheet')).toBeVisible();
    await expect(page.getByTestId('publish-auth-gate')).toBeVisible();
    await expect(page.getByTestId('publish-public-notice')).toBeVisible();
    await expect(page.getByTestId('publish-signin-browser')).toHaveCount(0);
    await page.getByTestId('publish-signin-sync').click();

    await expect(page.getByTestId('publish-wizard')).toHaveAttribute('data-step', '1');
    await page.getByTestId('publish-wizard-slug').fill('taken-book');
    await page.getByTestId('publish-wizard-title').fill('Lantern Stories');
    await page.getByTestId('publish-wizard-author').fill('Nadia Tan');
    await page.getByTestId('publish-wizard-next-1').click();

    await expect(page.getByTestId('publish-wizard')).toHaveAttribute('data-step', '2');
    const step2Checks = page.getByTestId('publish-wizard-chapters').locator('input[type="checkbox"]');
    const totalChapters = await step2Checks.count();
    expect(totalChapters).toBeGreaterThanOrEqual(2);
    for (let i = 1; i < totalChapters; i++) {
      if (await step2Checks.nth(i).isChecked()) {
        await step2Checks.nth(i).uncheck();
      }
    }
    if (!(await step2Checks.nth(0).isChecked())) {
      await step2Checks.nth(0).check();
    }
    await page.getByTestId('publish-wizard-next-2').click();

    await expect(page.getByTestId('publish-wizard')).toHaveAttribute('data-step', '3');
    await page.getByTestId('publish-wizard-launch').click();

    await expect(page.getByTestId('publish-wizard')).toHaveAttribute('data-step', '1');
    await expect(page.getByTestId('publish-slug-taken')).toBeVisible();

    await page.getByTestId('publish-wizard-slug').fill('lantern-stories');
    await page.getByTestId('publish-wizard-next-1').click();
    await expect(step2Checks.nth(0)).toBeChecked();
    await expect(step2Checks.nth(1)).not.toBeChecked();
    await page.getByTestId('publish-wizard-next-2').click();
    await page.getByTestId('publish-wizard-launch').click();

    await expect(page.getByTestId('publish-weekly-drop')).toBeVisible();
    await expect(page.getByTestId('publish-receipt')).toBeVisible();
    await expect(page.getByTestId('publish-open')).toBeVisible();
    await expect(page.locator('[data-testid="binder-publish-cue"][data-cue="live"]')).toHaveCount(1);

    const firstLiveId = await page.locator('[data-testid="binder-node"]:has([data-cue="live"])').first().getAttribute('data-node-id');
    expect(firstLiveId).toBeTruthy();

    await page.evaluate((id) => {
      window.__kalemMock?.publish.markEdited(id!);
    }, firstLiveId);

    await page.getByTestId('publish-close').click();
    await expect(page.locator('[data-testid="binder-publish-cue"][data-cue="edited"]')).toHaveCount(1);

    await page.getByTestId('publish-open').click();
    await expect(page.getByTestId('publish-next-up')).toBeVisible();
    await expect(page.getByTestId('publish-next-up').locator('input[type="checkbox"]').first()).toBeChecked();
    await expect(page.getByTestId('publish-edited-list')).toBeVisible();
    await expect(page.getByTestId('publish-edited-list').locator('input[type="checkbox"]').first()).not.toBeChecked();

    await page.getByTestId('publish-run-btn').click();
    await expect(page.getByTestId('publish-receipt-undo')).toBeVisible();

    await page.evaluate(() => {
      window.__kalemMock?.publish.setStudioNodeCount(2, true);
    });
    await page.getByTestId('publish-receipt-undo').click();
    await expect(page.getByTestId('confirm-sheet')).toBeVisible();
    await page.getByTestId('confirm-ok').click();
    await expect(page.getByTestId('publish-rollback-whole-confirm')).toBeVisible();
    await page.getByTestId('publish-rollback-whole-ok').click();
    await expect(page.getByTestId('publish-rollback-whole-confirm')).toHaveCount(0);

    await page.evaluate(() => {
      window.__kalemMock?.publish.setNextRunClash([{ node_id: 'ch_clash', title: 'Remote Chapter' }]);
    });
    await page.getByTestId('publish-run-btn').click();
    await expect(page.getByTestId('publish-clash-view')).toBeVisible();
    await page.getByTestId('publish-clash-refresh').click();
    await expect(page.getByTestId('publish-weekly-drop')).toBeVisible();

    await page.evaluate(() => {
      window.__kalemMock?.publish.setSiteState('unpublished');
    });
    await page.getByTestId('publish-run-btn').click();
    await expect(page.getByTestId('publish-offline-confirm')).toBeVisible();
    await page.getByTestId('publish-bring-online-btn').click();
    await expect(page.getByTestId('publish-receipt')).toBeVisible();
  });

  test('shows Settings Publish tab comparison, copies bare Studio URL, and lists Publish Help entries', async ({ page }) => {
    const u = await openSample(page);
    await page.evaluate(() => {
      window.__kalemMock?.publish.setSignedIn(true);
    });

    await u.settingsOpen.click();
    await expect(page.getByTestId('settings-tab-publish')).toBeVisible();
    await page.getByTestId('settings-tab-publish').click();
    await expect(page.getByTestId('settings-publish')).toBeVisible();
    await expect(page.getByTestId('publish-sync-comparison')).toBeVisible();

    let copied = '';
    await page.evaluate(() => {
      Object.defineProperty(navigator, 'clipboard', {
        configurable: true,
        value: {
          writeText: async (text: string) => {
            (window as unknown as { __copiedStudioUrl?: string }).__copiedStudioUrl = text;
          },
        },
      });
    });
    await page.getByTestId('publish-settings-copy-studio').click();
    copied = await page.evaluate(() => (window as unknown as { __copiedStudioUrl?: string }).__copiedStudioUrl ?? '');
    expect(copied).toBe('https://studio.kalem.ink');
    expect(copied).not.toContain('code=');

    await page.getByTestId('publish-settings-open-studio').click();
    const opened = await page.evaluate(() => window.__kalemMock?.publish.studioOpened() ?? 0);
    expect(opened).toBe(1);

    await page.getByTestId('settings-tab-help').click();
    await expect(page.locator('[data-testid="help-entry"][data-slug^="publish-"]')).toHaveCount(6);
  });

  test('offers Publish Studio handoff in Comic Storyboard Export menu', async ({ page }) => {
    await page.goto('/');
    const u = ui(page);
    await expect(u.welcome).toBeVisible();
    await page.getByTestId('welcome-template-comic').click();
    await u.welcomeTitle.fill('Night Ink');
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeCreate.click();
    await expect(u.write).toBeVisible();
    await u.node('Chapter 1').click();
    await expect(page.getByTestId('storyboard-bar')).toBeVisible();

    await page.evaluate(() => {
      window.__kalemMock?.publish.setSignedIn(true);
    });
    await page.getByTestId('storyboard-export-btn').click();
    await expect(page.getByTestId('storyboard-studio-btn')).toBeVisible();
    await page.getByTestId('storyboard-studio-btn').click();
    const opened = await page.evaluate(() => window.__kalemMock?.publish.studioOpened() ?? 0);
    expect(opened).toBe(1);
  });

  test('keeps PublishSheet open on same-id metadata update and resets cleanly when switching projects mid-publish', async ({ page }) => {
    await openSample(page);
    await page.getByTestId('compile-open').click();
    await page.getByTestId('publish-compile-cta').click();
    await expect(page.getByTestId('publish-sheet')).toBeVisible();
    await expect(page.getByTestId('publish-signin-browser')).toHaveCount(0);
    await page.getByTestId('publish-signin-sync').click();
    await page.getByTestId('publish-wizard-slug').fill('lantern-switch-test');
    await page.getByTestId('publish-wizard-title').fill('Lantern Switch');
    await page.getByTestId('publish-wizard-author').fill('Nadia Tan');
    await page.getByTestId('publish-wizard-next-1').click();
    await page.getByTestId('publish-wizard-next-2').click();
    await page.getByTestId('publish-wizard-launch').click();
    await expect(page.getByTestId('publish-weekly-drop')).toBeVisible();
    await expect(page.getByTestId('publish-open')).toBeVisible();

    await page.evaluate(async () => {
      await window.__kalemMock!.app.project.setTargets({ project: 50_000, session: 500, unit: 'words' });
    });
    await expect(page.getByTestId('publish-sheet')).toBeVisible();
    await expect(page.getByTestId('publish-weekly-drop')).toBeVisible();

    await page.evaluate(() => {
      window.__kalemMock!.publish.holdNextRun();
    });
    await page.getByTestId('publish-run-btn').click();
    await expect(page.getByTestId('publish-progress')).toBeVisible();

    await page.evaluate(async () => {
      await window.__kalemMock!.app.project.create('/home/writer/kalem-projects/switch-target', 'Second Novel', 'novel');
      window.__kalemMock!.publish.releaseHeldRun();
    });

    await expect(page.getByTestId('publish-sheet')).toHaveCount(0);
    await expect(page.getByTestId('publish-open')).toHaveCount(0);
    await expect(page.locator('[data-testid="binder-publish-cue"]')).toHaveCount(0);

    await page.getByTestId('compile-open').click();
    await page.getByTestId('publish-compile-cta').click();
    await expect(page.getByTestId('publish-progress')).toHaveCount(0);
    await expect(page.getByTestId('publish-receipt')).toHaveCount(0);
    await expect(page.getByTestId('publish-error')).toHaveCount(0);
    await expect(page.getByTestId('publish-wizard')).toHaveAttribute('data-step', '1');
    await expect(page.getByTestId('publish-wizard-title')).toHaveValue('Second Novel');
    await expect(page.getByTestId('publish-weekly-drop')).toHaveCount(0);
  });

  test('creates, lists, and revokes opt-in hosted quote card links for published prose chapters', async ({ page }) => {
    await openSample(page);
    await page.getByTestId('compile-open').click();
    await page.getByTestId('publish-compile-cta').click();
    await expect(page.getByTestId('publish-signin-browser')).toHaveCount(0);
    await page.getByTestId('publish-signin-sync').click();
    await page.getByTestId('publish-wizard-slug').fill('lantern-quote-links');
    await page.getByTestId('publish-wizard-title').fill('Lantern Quotes');
    await page.getByTestId('publish-wizard-author').fill('Nadia Tan');
    await page.getByTestId('publish-wizard-next-1').click();
    await page.getByTestId('publish-wizard-next-2').click();
    await page.getByTestId('publish-wizard-launch').click();
    await expect(page.getByTestId('publish-weekly-drop')).toBeVisible();
    await page.getByTestId('publish-close').click();

    const u = ui(page);
    await u.node('Platform at Dusk').click();
    await expect(u.editor).toBeVisible();
    await u.editor.click();
    await page.keyboard.press('Control+a');
    const box = (await u.lines.first().boundingBox())!;
    await page.mouse.click(box.x + 20, box.y + box.height / 2, { button: 'right' });
    await page.getByTestId('editor-menu-quote-card').click();
    await expect(page.getByTestId('quote-card-modal')).toBeVisible();
    await expect(page.getByTestId('quote-card-link-section')).toBeVisible();
    await expect(page.getByTestId('quote-card-share-link')).toBeEnabled();

    await page.getByTestId('quote-card-share-link').click();
    await expect(page.getByTestId('quote-card-link-result')).toBeInViewport();
    const urlText = (await page.getByTestId('quote-card-link-url').textContent())?.trim() ?? '';
    expect(urlText).toMatch(/^https:\/\/lantern-quote-links\.kalem\.page\/q\/[a-z2-7]{26}$/);

    await page.setViewportSize({ width: 390, height: 740 });
    await expect(page.getByTestId('quote-card-link-result')).toBeInViewport();
    await page.setViewportSize({ width: 1280, height: 800 });

    await page.getByTestId('quote-card-text').fill('UNPUBLISHED_LOCAL_DRAFT_TEXT');
    await expect(page.getByTestId('quote-card-link-result')).toBeInViewport();
    await expect(page.getByTestId('quote-card-link-stale')).toBeInViewport();
    await page.getByTestId('quote-card-share-link').click();
    await expect(page.getByTestId('quote-card-link-error')).toBeInViewport();
    await page.getByTestId('quote-card-close').click();

    await page.getByTestId('publish-open').click();
    await expect(page.getByTestId('publish-quote-links-section')).toBeVisible();
    await page.getByTestId('publish-quote-links-toggle').click();
    const rows = page.locator('[data-testid^="publish-quote-link-row-"]');
    await expect(rows).toHaveCount(1);
    await page.locator('[data-testid^="publish-quote-link-revoke-"]').first().click();
    await expect(page.getByTestId('publish-quote-links-empty')).toBeVisible();
  });
});

test.describe('Publish capability on: signed out of Sync prompts Sync settings without browser path', () => {
  test.use({
    mockConfig: {
      capabilities: { publish: true, sync: true },
      publish: {
        signedIn: false,
        syncSignedIn: false,
      },
    },
  });

  test('hides dead browser sign-in and routes users to Settings › Sync when Sync is signed out', async ({ page }) => {
    const u = await openSample(page);
    await page.getByTestId('compile-open').click();
    await page.getByTestId('publish-compile-cta').click();
    await expect(page.getByTestId('publish-auth-gate')).toBeVisible();
    await expect(page.getByTestId('publish-signin-browser')).toHaveCount(0);
    await expect(page.getByTestId('publish-signin-sync')).toHaveCount(0);
    await expect(page.getByTestId('publish-sync-required')).toBeVisible();
    await expect(page.getByTestId('publish-open-sync-settings')).toBeVisible();

    await page.getByTestId('publish-open-sync-settings').click();
    await expect(page.getByTestId('publish-sheet')).toHaveCount(0);
    await expect(u.settingsSheet).toBeVisible();
    await expect(page.getByTestId('settings-sync')).toBeVisible();
  });
});
