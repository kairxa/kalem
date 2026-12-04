import type { Page } from '@playwright/test';

import { translate } from '../../src/dev/mock-sample-lang';
import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { addSlot, chooseCandidate, onlyCulture, openFamilyFromRow } from '../helpers/family';
import { openPlot } from '../helpers/plot';
import { CAST, cmDoc, gotoWelcome, notesSettled, openNames, setCaret, settled, showView, ui, type Ui } from '../helpers/ui';

const LANGS = ['en', 'id'] as const;

for (const lang of LANGS) {
  const T = (s: string) => translate(s, lang);
  const out = () => `${test.info().project.outputDir}/site-shots/${lang}`;
  const settings = { locale: lang, hintsSeen: ['bubble'] };

  async function shot(page: Page, name: string) {
    await page.mouse.move(0, 0);
    await page.waitForTimeout(600);
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: `${out()}/${name}.png` });
  }
  async function openSample(page: Page): Promise<Ui> {
    const u = await gotoWelcome(page);
    await u.recent(T(SAMPLE_TITLE)).click();
    await expect(u.tree).toBeVisible();
    await expect(u.node(T('Platform at Dusk'))).toBeVisible();
    await settled(page);
    return u;
  }
  async function openScene(page: Page, title: string): Promise<Ui> {
    const u = ui(page);
    await u.node(T(title)).click();
    await expect(u.sceneTitle).toHaveText(T(title));
    await expect(u.editor).toBeVisible();
    return u;
  }
  async function caretInParagraph(page: Page, n: number, offset = -1) {
    const doc = await cmDoc(page);
    const starts = [0, ...[...doc.matchAll(/\n\n/g)].map((m) => m.index! + 2)];
    const start = starts[Math.min(n, starts.length - 1)];
    const end = doc.indexOf('\n', start) === -1 ? doc.length : doc.indexOf('\n', start);
    await setCaret(page, offset < 0 ? end : start + offset);
  }
  const hideCaret = (page: Page) => page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });

  test.describe(`site shots (${lang})`, () => {
    test.describe('the sample', () => {
      test.use({ mockConfig: { sampleLang: lang, settings: { ...settings, sessionMode: 'midnight' } } });

      test(`06 the Write view, live styling (${lang})`, async ({ page }) => {
        const u = await openSample(page);
        await openScene(page, 'Lanterns on the Water');
        await page.keyboard.press('Control+Backslash');
        await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
        const doc = await cmDoc(page);
        await setCaret(page, doc.indexOf('**') + 3);
        await shot(page, '06-editor-live');
      });

      test(`07 focus mode (${lang})`, async ({ page }) => {
        const u = await openSample(page);
        await openScene(page, 'Platform at Dusk');
        await caretInParagraph(page, 1);
        await page.keyboard.press('Control+Period');
        await expect(u.app).toHaveAttribute('data-focus', 'true');
        await shot(page, '07-focus');
      });

      test(`15 the corkboard (${lang})`, async ({ page }) => {
        await openSample(page);
        await openScene(page, 'Lanterns on the Water');
        await showView(page, 'corkboard');
        await shot(page, '15-corkboard');
      });

      test(`23 History with the inline compare (${lang})`, async ({ page }) => {
        await openSample(page);
        await openScene(page, 'Platform at Dusk');
        const u = await showView(page, 'history');
        await u.versionsOf('snapshot').filter({ hasText: T('Before the rooftop rewrite') }).click();
        await expect(u.compareIns.first()).toBeVisible();
        await shot(page, '23-history');
      });

      test(`45 the Entry desk: Kai Asano (${lang})`, async ({ page }) => {
        const u = await openSample(page);
        await u.codexRow('Kai Asano').first().click();
        await expect(u.deskEntry).toBeVisible();
        await expect(u.appearsRows.first()).toBeVisible();
        await shot(page, '45-codex-entry');
      });
    });

    test.describe('the mockup scene', () => {
      test.use({ mockConfig: { seed: 'mockup', sampleLang: lang, settings } });

      test(`55 margin notes (${lang})`, async ({ page }) => {
        const u = await openSample(page);
        await openScene(page, 'Lanterns on the Water');
        await hideCaret(page);
        const doc = await cmDoc(page);
        await setCaret(page, doc.indexOf('Kai Asano'));
        await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
        await notesSettled(page);
        await shot(page, '55-margin-notes');
      });

      test(`170 the family panel (${lang})`, async ({ page }) => {
        const u = await openSample(page);
        await openNames(page);
        await onlyCulture(page, 'es');
        await openFamilyFromRow(page, u.names.rows.first());
        await chooseCandidate(await addSlot(page, 'father'), 0);
        await chooseCandidate(await addSlot(page, 'mother'), 0);
        await addSlot(page, 'child');
        await shot(page, '170-family-panel-es');
      });
    });

    test.describe('revision rounds', () => {
      test.use({ mockConfig: { seed: 'revised', sampleLang: lang, settings } });

      test(`120 revision marks (${lang})`, async ({ page }) => {
        const u = await openSample(page);
        await openScene(page, 'Lanterns on the Water');
        await hideCaret(page);
        await expect(u.revision.mark(2).first()).toBeVisible();
        await caretInParagraph(page, 4);
        await notesSettled(page);
        await shot(page, '120-revision-marks');
      });
    });

    test.describe('the plot grid', () => {
      test.use({ mockConfig: { seed: 'plot', sampleLang: lang, settings } });

      test(`142 the plot grid with beats (${lang})`, async ({ page }) => {
        await openSample(page);
        await openPlot(page);
        await shot(page, '142-plot-grid-beats');
      });
    });
  });
}

