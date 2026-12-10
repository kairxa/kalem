import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import type { Locator, Page } from '@playwright/test';

import { expect } from '../fixtures';
import { GUIDE_TIMELINE_SCENE } from '../../src/dev/mock-backend';
import { GUIDE_CHAPTERS, helpTextFor, TOPIC_NAMES, type HelpEntry } from '../../src/lib/help';
import { isNotYetPlace, SHOW_PLACE_NAMES, showTargetFor, type CompactKind } from '../../src/lib/help/show';
import { mergeSyncEntries, type PublishHelp, type SyncHelp } from '../../src/lib/help/sync';
import { axe } from './axe';
import { t } from './i18n';
import { mock } from './ipc';
import { ui } from './ui';

const helpDir = join(dirname(fileURLToPath(import.meta.url)), '../../src/lib/help');
const helpEntries = JSON.parse(readFileSync(join(helpDir, 'entries.json'), 'utf8')) as HelpEntry[];
const syncHelpData = JSON.parse(readFileSync(join(helpDir, 'entries-sync.json'), 'utf8')) as SyncHelp;
const publishHelpData = JSON.parse(readFileSync(join(helpDir, 'entries-publish.json'), 'utf8')) as PublishHelp;
const l4HelpSlugs = ['sync-history', 'sync-storage', 'sync-history-paused', 'sync-status'];

export async function recordRings(page: Page): Promise<void> {
  await page.evaluate(() => {
    const w = window as unknown as { __ringed?: Set<Element> };
    if (w.__ringed) return w.__ringed.clear();
    const ringed = new Set<Element>();
    w.__ringed = ringed;
    new MutationObserver((records) => {
      for (const r of records) if ((r.target as Element).hasAttribute('data-show-ring')) ringed.add(r.target as Element);
    }).observe(document.body, { subtree: true, attributes: true, attributeFilter: ['data-show-ring'] });
  });
}

export async function expectRinged(el: Locator, message?: string): Promise<void> {
  await expect
    .poll(() => el.evaluate((e) => (window as unknown as { __ringed?: Set<Element> }).__ringed?.has(e) ?? false), { message })
    .toBe(true);
}

export async function walkHelpShowPlaces(
  page: Page,
  opts: {
    lang: 'en' | 'id';
    sync: boolean;
    compact: CompactKind;
    platform?: 'android' | 'linux';
    checkAxeOnL4?: boolean;
    openHelp: () => Promise<void>;
    closeAfterStep?: () => Promise<void>;
  },
): Promise<void> {
  const { lang, sync, compact, openHelp } = opts;
  const platform = opts.platform ?? (compact ? 'android' : 'linux');
  const u = ui(page);
  const expected = sync ? mergeSyncEntries(helpEntries, syncHelpData.entries) : helpEntries;
  const shown = expected.filter((e) => e.show);

  await openHelp();
  const help = page.getByTestId('help-page');
  await expect(help).toBeVisible();
  if (sync) {
    await expect(help.locator('[data-slug="sync-keychain"] summary')).toBeVisible();
  }
  await expect(help.getByTestId('help-entry')).toHaveCount(expected.length);
  await expect(help.getByTestId('help-show')).toHaveCount(shown.length);

  const topic = help.locator('[data-topic="13"]');
  if (sync) {
    await expect(topic).toHaveText(syncHelpData.topic[lang]);
    for (const slug of l4HelpSlugs) {
      await expect(help.locator(`[data-slug="${slug}"] summary`)).toBeVisible();
    }
  } else {
    await expect(help.locator('[data-topic="12"]')).toHaveText(TOPIC_NAMES[lang][11]);
    await expect(topic).toHaveCount(0);
    await expect(help.locator('[data-slug="what-is-sync"], [data-slug^="sync-"], [data-place^="sync-"]')).toHaveCount(0);
  }

  for (const override of syncHelpData.entries.filter((e) => e.topic !== 13)) {
    const base = helpEntries.find((e) => e.slug === override.slug)!;
    const text = helpTextFor(sync ? override : base, lang, platform);
    const details = help.locator(`[data-slug="${override.slug}"]`);
    await details.locator('summary').click();
    await expect(details.locator('.answer')).toHaveText(text.a);
  }
  await page.keyboard.press('Escape');
  await expect(u.settingsSheet).toBeHidden();

  for (const entry of shown) {
    await recordRings(page);
    const place = entry.show!;
    const target = showTargetFor(place, compact);
    const resolved = helpTextFor(entry, lang, platform);
    await openHelp();
    const details = page.locator(`[data-testid="help-entry"][data-slug="${entry.slug}"]`);
    if (!(await details.evaluate((d) => (d as HTMLDetailsElement).open))) await details.locator('summary').click();
    const l4Entry = l4HelpSlugs.includes(entry.slug);
    if (l4Entry || entry.slug === 'sync-keychain' || (platform === 'android' && entry[lang].android)) {
      await expect(details.locator('summary')).toHaveText(resolved.q);
      await expect(details.locator('.answer')).toHaveText(resolved.a);
      await expect(details.locator('.where')).toHaveText(`${t(lang, 'help.where')} ${resolved.where}`);
    }
    const show = details.getByTestId('help-show');
    await expect(show, `${entry.slug}: data-place`).toHaveAttribute('data-place', place);
    await expect(show, `${entry.slug}: label`).toHaveText(t(lang, 'help.showMe'));
    if (opts.checkAxeOnL4 && l4Entry) expect(await axe(page, `[data-slug="${entry.slug}"]`), entry.slug).toEqual([]);
    await show.click();
    if (target.settingsPage) {
      await expect(u.settingsSheet, `${entry.slug}: the sheet stays open`).toBeVisible();
      await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', target.settingsPage);
    } else {
      await expect(u.settingsSheet, `${entry.slug}: the sheet closes`).toBeHidden();
    }
    const el = page.locator(target.selector).first();
    await expect(el, `${entry.slug}: the target shows`).toBeVisible();
    await expectRinged(el, `${entry.slug}: the target is ringed`);
    if (isNotYetPlace(place, compact)) {
      await expect(el, `${entry.slug}: shows computer placeholder`).toContainText(t(lang, 'mobile.notYet'));
    }
    if (target.focus) {
      const keys = target.focusSelector ? page.locator(target.focusSelector).first() : el;
      await expect(keys, `${entry.slug}: the keys are on the focusable control`).toBeFocused();
    }
    if (place === 'plot' && !isNotYetPlace(place, compact)) {
      await expect(page.locator('[data-testid="plot-view"] :focus'), `${entry.slug}: the keys are in the grid`).toHaveCount(1);
    }
    if (place === 'corkboard' && !isNotYetPlace(place, compact)) {
      const tree = await mock.tree(page);
      await expect(page.getByTestId('corkboard'), `${entry.slug}: the manuscript scope`).toHaveAttribute('data-scope', `folder:${tree.manuscript.id}`);
    }
    const name =
      place === 'sync-settings' || place === 'sync-state'
        ? syncHelpData.topic
        : place === 'publish-sheet' || place === 'settings-publish'
          ? publishHelpData.topic
          : SHOW_PLACE_NAMES[place];
    await expect(page.getByTestId('show-announce'), `${entry.slug}: the jump is announced`).toHaveText(t(lang, 'help.showing', { place: name[lang] }));
    if (opts.closeAfterStep) {
      await opts.closeAfterStep();
    } else {
      await page.keyboard.press('Escape');
      await expect(page.locator('[data-chrome="sheet"][aria-modal="true"]'), `${entry.slug}: no sheet left open`).toHaveCount(0);
    }
  }

  await openHelp();
  await page.getByTestId('help-guide-open').click();
  await expect(u.settingsSheet).toBeHidden();
  await expect(u.sceneTitle).toHaveText(TOPIC_NAMES[lang][0]);
  const tree = await mock.tree(page);
  expect(tree.manuscript.children.map((chapter) => chapter.title)).toEqual(GUIDE_CHAPTERS[lang]);
  const last = tree.manuscript.children.at(-1)!;
  expect(last.children.map((scene) => scene.title)).toEqual([
    ...TOPIC_NAMES[lang].slice(9),
    ...(sync ? [syncHelpData.topic[lang]] : []),
    GUIDE_TIMELINE_SCENE[lang],
  ]);
}
