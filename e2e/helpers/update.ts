import type { Page } from '@playwright/test';

export const UPD = {
  pill: '[data-testid="titlebar-alpha"]',
  gear: '[data-testid="settings-open"]',
  section: '[data-testid="settings-updates"]',
  auto: '[data-testid="update-auto"]',
  check: '[data-testid="update-check"]',
  status: '[data-testid="update-status"]',
  progress: '[data-testid="update-progress"]',
  notes: '[data-testid="update-notes"]',
  restart: '[data-testid="update-restart"]',
  note: '[data-testid="alpha-note"]',
  noteAuto: '[data-testid="alpha-note-auto"]',
  noteOk: '[data-testid="alpha-note-ok"]',
  aboutVersion: '[data-testid="about-version"]',
  aboutAlpha: '[data-testid="about-alpha"]',
  aboutEdition: '[data-testid="about-edition"]',
} as const;

export const upd = {
  offer: (page: Page, o: { version: string; notes?: string; url?: string; signedFile?: string; total?: number; failDownload?: string }) => page.evaluate((x) => window.__kalemMock!.update.offer(x), o),
  none: (page: Page) => page.evaluate(() => window.__kalemMock!.update.none()),
  fail: (page: Page, failure: string) => page.evaluate((f) => window.__kalemMock!.update.fail(f), failure),
  hold: (page: Page) => page.evaluate(() => window.__kalemMock!.update.hold()),
  release: (page: Page) => page.evaluate(() => window.__kalemMock!.update.release()),
  progress: (page: Page, downloaded: number, total: number | null) => page.evaluate(([d, t]) => window.__kalemMock!.update.progress(d as number, t as number | null), [downloaded, total] as const),
  requests: (page: Page) => page.evaluate(() => window.__kalemMock!.update.requests()),
  installs: (page: Page) => page.evaluate(() => window.__kalemMock!.update.installs()),
  installFail: (page: Page, when: 'before' | 'after' | null) => page.evaluate((w) => window.__kalemMock!.update.installFail(w), when),
  restart: (page: Page, r: { from: string; to: string; reopen: string | null }) => page.evaluate((x) => window.__kalemMock!.update.restart(x), r),
  state: (page: Page) => page.evaluate(() => (window.__kalemMock!.update.status() as { state: string }).state),
};
