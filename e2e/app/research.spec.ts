import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import type { Locator, Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { dropFiles, dragOverFiles, type FileSpec } from '../helpers/images';
import { appCalls, ipcCalls, ipcMark, mock, waitForIpc, timers } from '../helpers/ipc';
import { chooseCheckpoint, cmDoc, openResearch, openSample, setCaret, showResearch, showView } from '../helpers/ui';

const fixtures = join(dirname(fileURLToPath(import.meta.url)), '../fixtures/research');
const b64Of = (file: string) => readFileSync(join(fixtures, file)).toString('base64');
const FERRY = b64Of('ferry-timetable-1989.pdf');
const FORTY = b64Of('forty-pages.pdf');
const BROKEN = b64Of('broken.pdf');
const SHIOMI = b64Of('shiomi-map-1200x800.png');

const SETTINGS = { hintsSeen: ['bubble'] };
test.use({ mockConfig: { seed: 'research', settings: SETTINGS } });

const ORDER = ['Ferry timetable 1989', 'Interview', 'Lantern festival notes', 'Shiomi map', 'Tōrō nagashi: floating lanterns'];
const MB = 1024 * 1024;

const pdfFile = (name: string, b64 = FERRY): FileSpec => ({ name, b64, type: 'application/pdf' });
const pngFile = (name: string, b64 = SHIOMI): FileSpec => ({ name, b64, type: 'image/png' });
const centre = async (loc: Locator) => {
  const b = (await loc.boundingBox())!;
  return { x: b.x + b.width / 2, y: b.y + Math.min(b.height / 2, 40) };
};
const rowTitles = (page: Page) => page.getByTestId('research-row-title').allInnerTexts();

async function watchPage(page: Page) {
  await page.addInitScript(() => {
    const w = window as unknown as { __csp: string[]; __sawLoading: boolean };
    w.__csp = [];
    w.__sawLoading = false;
    document.addEventListener('securitypolicyviolation', (e) => w.__csp.push(`${e.violatedDirective} ${e.blockedURI}`));
    new MutationObserver(() => {
      if (document.querySelector('[data-testid="research-pdf-loading"]')) w.__sawLoading = true;
    }).observe(document, { childList: true, subtree: true });
  });
}

async function withAppCsp(page: Page) {
  const conf = JSON.parse(readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../../src-tauri/tauri.conf.json'), 'utf8')) as { app: { security: { csp: string } } };
  const csp = conf.app.security.csp.replace(/connect-src ([^;]*)/, 'connect-src $1 data:');
  expect(csp).toContain("default-src 'self'");
  await page.route(
    (url) => url.pathname === '/' || url.pathname.endsWith('.html'),
    async (route) => {
      if (route.request().resourceType() !== 'document') return route.fallback();
      const res = await route.fetch();
      await route.fulfill({ response: res, headers: { ...res.headers(), 'content-security-policy': csp } });
    },
  );
}

function trackRequests(page: Page) {
  const urls: string[] = [];
  page.on('request', (r) => urls.push(r.url()));
  return {
    urls,
    pdfjs: () => urls.filter((u) => /pdfjs-dist|pdf\.worker/.test(u)),
    worker: () => urls.filter((u) => /pdf\.worker/.test(u) && !/\?url/.test(u) && /\.mjs/.test(u)),
    foreign: () => urls.filter((u) => !/^(http:\/\/127\.0\.0\.1:\d+\/|data:|blob:)/.test(u)),
  };
}

const canvasColours = (page: Page, n: number): Promise<number> =>
  page.evaluate((nth) => {
    const c = document.querySelector<HTMLCanvasElement>(`[data-testid="research-pdf-page"][data-page="${nth}"] canvas`);
    if (!c) return -1;
    const g = c.getContext('2d')!;
    const seen = new Set<string>();
    for (let i = 0; i < 32; i++) {
      for (let j = 0; j < 32; j++) {
        const d = g.getImageData(Math.floor(((i + 0.5) * c.width) / 32), Math.floor(((j + 0.5) * c.height) / 32), 1, 1).data;
        seen.add(`${d[0]},${d[1]},${d[2]},${d[3]}`);
      }
    }
    return seen.size;
  }, n);

const renderedPages = (page: Page) => page.locator('[data-testid="research-pdf-page"][data-rendered="true"]').count();

async function openPdf(page: Page, title = 'Ferry timetable 1989') {
  const u = await openResearch(page, title);
  await expect(u.research.view).toHaveAttribute('data-kind', 'pdf');
  await expect(u.research.page.first()).toBeVisible();
  return u;
}

test.describe('the Research section of Contents (#14)', () => {
  test('sits between Codex and Collections, with its count and one row per item in listing order', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.research.section).toBeVisible();
    const position = (a: string, b: string) => page.evaluate(([x, y]) => !!(document.querySelector(`[data-testid="${x}"]`)!.compareDocumentPosition(document.querySelector(`[data-testid="${y}"]`)!) & Node.DOCUMENT_POSITION_FOLLOWING), [a, b]);
    expect(await position('codex-section', 'research-section'), 'Research after Codex').toBe(true);
    expect(await position('research-section', 'binder-collections'), 'Research before Collections').toBe(true);
    await expect(page.locator('#contents-research')).toHaveCount(1);
    await expect(page.getByTestId('research-count')).toHaveText('5');
    expect(await rowTitles(page)).toEqual(ORDER);
    const listing = (await mock.research(page)).items.map((i) => i.title);
    expect(await rowTitles(page), 'row order = listing order').toEqual(listing);
  });

  test('every row has its kind, its icon tile and its tag', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.research.rows).toHaveCount(5);
    const rows = await u.research.rows.evaluateAll((els) =>
      els.map((e) => ({
        title: e.querySelector('[data-testid="research-row-title"]')?.textContent,
        kind: e.getAttribute('data-kind'),
        clip: e.getAttribute('data-clip'),
        icon: e.querySelector('[data-icon]')?.getAttribute('data-icon'),
        tag: e.querySelector('[data-testid="research-row-tag"]')?.textContent ?? null,
        id: e.getAttribute('data-id'),
        path: e.getAttribute('data-path'),
      })),
    );
    expect(rows.map((r) => [r.title, r.kind, r.icon, r.tag])).toEqual([
      ['Ferry timetable 1989', 'pdf', 'doc', 'PDF'],
      ['Interview', 'other', 'doc', 'DOCX'],
      ['Lantern festival notes', 'note', 'note', null],
      ['Shiomi map', 'image', 'image', 'PNG'],
      ['Tōrō nagashi: floating lanterns', 'note', 'link', null],
    ]);
    expect(rows.map((r) => r.clip)).toEqual([null, null, null, null, 'true']);
    expect(rows.filter((r) => r.kind === 'note').every((r) => !!r.id)).toBe(true);
    expect(rows.find((r) => r.title === 'Shiomi map')!.path).toBe('research/Shiomi map.png');
  });

  test.describe('seed mockup', () => {
    test.use({ mockConfig: { seed: 'mockup', settings: SETTINGS } });

    test('shows the hint and no rows', async ({ page }) => {
      const u = await openSample(page);
      await expect(u.research.empty).toBeVisible();
      await expect(u.research.empty).toHaveText(t('en', 'research.empty'));
      await expect(u.research.rows).toHaveCount(0);
      await expect(page.getByTestId('research-count')).toHaveCount(0);
    });
  });

  test('the rows are reachable by keyboard: Tab in, arrows move, Enter opens, Shift+F10 opens the menu', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);
    await u.research.add.focus();
    await page.keyboard.press('Tab');
    await expect(u.research.rows.first()).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(u.research.rows.nth(1)).toBeFocused();
    await page.keyboard.press('ArrowUp');
    await expect(u.research.rows.first()).toBeFocused();
    await page.keyboard.press('Shift+F10');
    await expect(u.research.menu).toBeVisible();
    await expect(u.research.menuOpen).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.research.menu).toBeHidden();
    await expect(u.research.rows.first(), 'focus back on the row').toBeFocused();
    await page.keyboard.press('Enter');
    await expect(u.research.view).toHaveAttribute('data-kind', 'pdf');
    await expect(u.research.rows.first()).toHaveAttribute('aria-current', 'true');
  });

  test('the menu of a note offers Open, Rename and Remove; a file has no Rename', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);
    await u.research.row('Lantern festival notes').hover();
    await u.research.row('Lantern festival notes').locator('xpath=following-sibling::button[@data-testid="research-row-menu"]').click();
    await expect(u.research.menuOpen).toHaveText(t('en', 'research.open'));
    await expect(u.research.menuRename).toHaveText(t('en', 'research.rename'));
    await expect(u.research.menuRemove).toHaveText(t('en', 'research.remove'));
    await page.keyboard.press('Escape');
    await u.research.row('Shiomi map').focus();
    await page.keyboard.press('Shift+F10');
    await expect(u.research.menuOpen).toBeVisible();
    await expect(u.research.menuRename).toHaveCount(0);
  });

  test('Rename edits a note’s title in place: type, Enter → node_rename(id, title); Esc cancels', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);
    const id = (await mock.research(page)).items.find((i) => i.title === 'Lantern festival notes')!.id!;
    await u.research.row('Lantern festival notes').focus();
    await page.keyboard.press('Shift+F10');
    await u.research.menuRename.click();
    const input = page.getByTestId('research-rename-input');
    await expect(input).toBeFocused();
    await page.keyboard.type('Obon notes');
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    const call = await waitForIpc(page, 'node_rename', { since: mark });
    expect(call.args).toEqual({ id, title: 'Obon notes' });
    await expect(u.research.row('Obon notes')).toBeVisible();
    expect((await mock.disk(page))['research/Lantern festival notes.md']).toContain('title: Obon notes');
    await u.research.row('Obon notes').focus();
    await page.keyboard.press('F2');
    await expect(input).toBeFocused();
    await page.keyboard.type('Never saved');
    const after = await ipcMark(page);
    await page.keyboard.press('Escape');
    await expect(input).toBeHidden();
    await expect(u.research.row('Obon notes')).toBeVisible();
    expect((await appCalls(page, after)).filter((c) => c.cmd === 'node_rename')).toEqual([]);
  });

  test('Remove asks first (naming the item and History), then removes; Cancel sends nothing', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);
    await u.research.row('Shiomi map').focus();
    await page.keyboard.press('Shift+F10');
    await u.research.menuRemove.click();
    await expect(u.confirm.sheet).toBeVisible();
    await expect(u.confirm.title).toHaveText(t('en', 'research.removeTitle', { title: 'Shiomi map' }));
    await expect(u.confirm.note).toHaveText(t('en', 'research.removeNote'));
    await u.confirm.cancel.click();
    expect(await ipcCalls(page, 'research_remove')).toHaveLength(0);
    await u.research.row('Shiomi map').focus();
    await page.keyboard.press('Shift+F10');
    await u.research.menuRemove.click();
    await u.confirm.ok.click();
    const call = await waitForIpc(page, 'research_remove');
    expect(call.args).toEqual({ path: 'research/Shiomi map.png' });
    await expect(u.research.row('Shiomi map')).toHaveCount(0);
    await expect(page.getByTestId('research-count')).toHaveText('4');
    expect((await mock.history(page)).at(-1)!.reason).toBe('before_research_remove');
  });

  test('a file over 20 MB says History can’t keep it', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalResearch(page, 'research/Scan.pdf', { bytes: 21 * MB });
    await expect(u.research.row('Scan')).toBeVisible();
    await u.research.row('Scan').focus();
    await page.keyboard.press('Shift+F10');
    await u.research.menuRemove.click();
    await expect(u.confirm.note).toHaveText(t('en', 'research.removeLarge'));
    await u.confirm.ok.click();
    const call = await waitForIpc(page, 'research_remove');
    expect((call.result as { kept: string[] }).kept).toHaveLength(1);
  });

  test.describe('with History off', () => {
    test.use({ mockConfig: { seed: 'research', settings: SETTINGS, historyLocation: 'broken' } });

    test('the confirmation says it can’t be undone', async ({ page }) => {
      const u = await openSample(page);
      await showResearch(page);
      await u.research.row('Shiomi map').focus();
      await page.keyboard.press('Shift+F10');
      await u.research.menuRemove.click();
      await expect(u.confirm.note).toHaveText(t('en', 'confirm.noteNoHistory'));
      await u.confirm.cancel.click();
    });
  });

  test('review fix: restoring the remove checkpoint brings the row back; an open note stays open and keeps saving', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Lantern festival notes');
    await expect(u.research.desk).toBeVisible();
    await u.research.row('Shiomi map').focus();
    await page.keyboard.press('Shift+F10');
    await u.research.menuRemove.click();
    await u.confirm.ok.click();
    await waitForIpc(page, 'research_remove');
    await expect(u.research.row('Shiomi map')).toHaveCount(0);
    await showView(page, 'history');
    await u.historyScope('project').check();
    await chooseCheckpoint(page, 'before_research_remove');
    const mark = await ipcMark(page);
    await u.restoreVersion.click();
    await u.restoreConfirm.click();
    await waitForIpc(page, 'history_restore', { since: mark });
    await showResearch(page);
    await expect(u.research.row('Shiomi map')).toHaveCount(1);
    await expect(page.getByTestId('research-count')).toHaveText('5');
    await showView(page, 'write');
    await expect(u.research.desk).toBeVisible();
    await expect(u.editor).toContainText('Paper lanterns');
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' Still here.');
    const id = (await mock.research(page)).items.find((i) => i.title === 'Lantern festival notes')!.id;
    const w = await waitForIpc(page, 'doc_write', { since: mark, match: (e) => (e.args as { id: string; body: string }).id === id && (e.args as { body: string }).body.includes('Still here.') });
    expect((w.result as { kind: string }).kind).toBe('written');
    expect((await appCalls(page, mark)).filter((c) => c.cmd === 'recovery_save')).toEqual([]);
  });

  test('review fix: a research note has no Comment or Footnote (no notes layer): Ctrl+Alt+M and Ctrl+Alt+F write nothing', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Lantern festival notes');
    await expect(u.research.desk).toBeVisible();
    const before = await cmDoc(page);
    await setCaret(page, 0, 3);
    await page.keyboard.press('Control+Alt+m');
    await page.keyboard.press('Control+Alt+f');
    await page.waitForTimeout(200);
    expect(await cmDoc(page)).toBe(before);
    await page.keyboard.press('Shift+F10');
    const menu = page.getByTestId('editor-menu');
    await expect(menu).toBeVisible();
    await expect(page.getByTestId('editor-menu-comment')).toHaveAttribute('aria-disabled', 'true');
    await expect(page.getByTestId('editor-menu-footnote')).toHaveAttribute('aria-disabled', 'true');
    await page.keyboard.press('Escape');
  });

  test('removing the open note leaves the empty desk: no later doc_write, no error', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Lantern festival notes');
    await expect(u.research.desk).toBeVisible();
    await expect(u.editor).toBeVisible();
    await u.research.row('Lantern festival notes').focus();
    await page.keyboard.press('Shift+F10');
    await u.research.menuRemove.click();
    const mark = await ipcMark(page);
    await u.confirm.ok.click();
    await waitForIpc(page, 'research_remove', { since: mark });
    await expect(u.research.desk).toHaveCount(0);
    await expect(u.editorEmpty).toBeVisible();
    await page.waitForTimeout(2500);
    expect((await appCalls(page, mark)).filter((c) => c.cmd === 'doc_write')).toEqual([]);
    await expect(page.locator('[data-testid="toast"][data-kind="error"]')).toHaveCount(0);
  });
});

test.describe('the contents jump button (#14)', () => {
  test('sits between Codex and Collections and scrolls Contents to the section', async ({ page }) => {
    const u = await openSample(page);
    const tiles = await page.locator('[data-testid^="contents-jump-"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')));
    const i = tiles.indexOf('contents-jump-research');
    expect(i).toBeGreaterThan(-1);
    expect(tiles[i - 1]).toBe('contents-jump-codex');
    expect(tiles[i + 1]).toBe('contents-jump-collections');
    await u.spineResearch.click();
    await expect(u.research.section).toBeInViewport();
  });
});

test.describe('adding from the UI (#15)', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: SETTINGS } });

  test('Add files… opens the dialog (several files; pdf, pictures, notes), imports once, focuses the first new row and says how many', async ({ page }) => {
    const u = await openSample(page);
    await mock.hostResearchFile(page, '/home/w/Ferry 1989.pdf', { b64: FERRY });
    await mock.hostResearchFile(page, '/home/w/Harbour.png', { b64: SHIOMI });
    await mock.dialog(page, ['/home/w/Ferry 1989.pdf', '/home/w/Harbour.png']);
    const mark = await ipcMark(page);
    await u.research.add.click();
    await u.research.addFiles.click();
    const dialog = await waitForIpc(page, 'plugin:dialog|open', { since: mark });
    const options = (dialog.args as { options?: { multiple?: boolean; filters?: { name: string; extensions: string[] }[] } }).options!;
    expect(options.multiple).toBe(true);
    expect(options.filters!.flatMap((f) => f.extensions)).toEqual(['pdf', 'png', 'jpg', 'jpeg', 'gif', 'webp', 'md', 'markdown', 'txt']);
    const call = await waitForIpc(page, 'research_import', { since: mark });
    expect(call.args).toEqual({ paths: ['/home/w/Ferry 1989.pdf', '/home/w/Harbour.png'] });
    expect(await rowTitles(page)).toEqual(['Ferry 1989', 'Harbour']);
    await expect(u.research.rows.first(), 'focus on the first new row').toBeFocused();
    await expect(u.toasts.filter({ hasText: t('en', 'research.added', { n: 2 }) })).toBeVisible();
    expect((await ipcCalls(page, 'research_import')).length).toBe(1);
  });

  test('a refused file is said, translated per reason; a big one says History won’t keep it', async ({ page }) => {
    const u = await openSample(page);
    await mock.hostResearchFile(page, '/home/w/report.docx', { b64: 'UEsDBA==' });
    await mock.hostResearchFile(page, '/home/w/scan.pdf', { bytes: 21 * MB });
    await mock.dialog(page, ['/home/w/report.docx', '/home/w/scan.pdf']);
    await u.research.add.click();
    await u.research.addFiles.click();
    await expect(u.research.row('scan')).toBeVisible();
    await expect(u.toasts.filter({ hasText: t('en', 'research.skipped', { n: 1, reason: t('en', 'research.why.unsupported') }) })).toBeVisible();
    await expect(u.toasts.filter({ hasText: t('en', 'research.largeAdded', { name: 'scan.pdf' }) })).toBeVisible();
    await expect(u.toasts.filter({ hasText: t('en', 'research.added', { n: 1 }) })).toBeVisible();
  });

  test('a cancelled dialog sends nothing', async ({ page }) => {
    const u = await openSample(page);
    await mock.dialog(page, null);
    const mark = await ipcMark(page);
    await u.research.add.click();
    await u.research.addFiles.click();
    await waitForIpc(page, 'plugin:dialog|open', { since: mark });
    await page.waitForTimeout(300);
    expect(await ipcCalls(page, 'research_import')).toEqual([]);
    await expect(u.research.rows).toHaveCount(0);
    await expect(u.research.add, 'focus back on +').toBeFocused();
  });

  test('a dialog that returns no file (an empty selection) sends nothing', async ({ page }) => {
    const u = await openSample(page);
    await mock.dialog(page, []);
    const mark = await ipcMark(page);
    await u.research.add.click();
    await u.research.addFiles.click();
    await waitForIpc(page, 'plugin:dialog|open', { since: mark });
    await page.waitForTimeout(300);
    expect(await ipcCalls(page, 'research_import')).toEqual([]);
    await expect(u.research.rows).toHaveCount(0);
    await expect(u.toasts).toHaveCount(0);
  });

  test('dropping files on the section shows the outline while over, then adds one file per drop in order', async ({ page }) => {
    const u = await openSample(page);
    const at = await centre(u.research.section);
    const files = [pdfFile('Ferry timetable.pdf'), pngFile('Harbour map.png')];
    await dragOverFiles(page, files, at);
    await expect(u.research.section).toHaveAttribute('data-drop', 'true');
    const mark = await ipcMark(page);
    expect(await dropFiles(page, files, at), 'the drop is taken (the webview does not navigate)').toBe(true);
    await expect(u.research.section).not.toHaveAttribute('data-drop', 'true');
    await expect.poll(async () => (await ipcCalls(page, 'research_add')).length).toBe(2);
    const adds = (await ipcCalls(page, 'research_add')).map((c) => (c.args as { name: string }).name);
    expect(adds).toEqual(['Ferry timetable.pdf', 'Harbour map.png']);
    expect((await appCalls(page, mark)).filter((c) => c.cmd === 'research_add').map((c) => (c.args as { data: string }).data.slice(0, 8))).toEqual([FERRY.slice(0, 8), SHIOMI.slice(0, 8)]);
    expect(await rowTitles(page)).toEqual(['Ferry timetable', 'Harbour map']);
  });

  test('dropping on the Research view adds too', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalResearch(page, 'research/First.pdf', { b64: FERRY });
    await openResearch(page, 'First');
    await expect(u.research.view).toBeVisible();
    const at = await centre(u.research.view);
    await dragOverFiles(page, [pngFile('Dropped.png')], at);
    await expect(u.research.view).toHaveAttribute('data-drop', 'true');
    await dropFiles(page, [pngFile('Dropped.png')], at);
    await expect(u.research.view).not.toHaveAttribute('data-drop', 'true');
    await expect(u.research.row('Dropped')).toBeVisible();
    expect((await ipcCalls(page, 'research_add')).map((c) => (c.args as { name: string }).name)).toEqual(['Dropped.png']);
  });

  test('a file over 100 MB is refused in the page and never read', async ({ page }) => {
    const u = await openSample(page);
    await page.evaluate(() => {
      const w = window as unknown as { __reads: number };
      w.__reads = 0;
      for (const [proto, name] of [[Blob.prototype, 'arrayBuffer'], [Blob.prototype, 'text'], [Blob.prototype, 'stream'], [FileReader.prototype, 'readAsArrayBuffer'], [FileReader.prototype, 'readAsDataURL']] as const) {
        const orig = (proto as unknown as Record<string, (...a: unknown[]) => unknown>)[name];
        (proto as unknown as Record<string, unknown>)[name] = function (...a: unknown[]) {
          w.__reads++;
          return orig.apply(this, a);
        };
      }
    });
    const at = await centre(u.research.section);
    await page.evaluate(
      ({ x, y }) => {
        const file = new File([new Uint8Array(8)], 'huge.pdf', { type: 'application/pdf' });
        Object.defineProperty(file, 'size', { value: 104857601 });
        const dt = new DataTransfer();
        dt.items.add(file);
        const target = document.elementFromPoint(x, y)!;
        for (const type of ['dragenter', 'dragover']) target.dispatchEvent(new DragEvent(type, { dataTransfer: dt, bubbles: true, cancelable: true, clientX: x, clientY: y }));
        target.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true, clientX: x, clientY: y }));
      },
      at,
    );
    await expect(u.toasts.filter({ hasText: t('en', 'research.skipped', { n: 1, reason: t('en', 'research.why.too_large') }) })).toBeVisible();
    expect(await ipcCalls(page, 'research_add')).toEqual([]);
    expect(await page.evaluate(() => (window as unknown as { __reads: number }).__reads), 'the file was never read').toBe(0);
    await expect(u.research.rows).toHaveCount(0);
  });

  test('New note creates "Untitled note", opens it with its title in the rename box, and typing replaces the title', async ({ page }) => {
    const u = await openSample(page);
    const mark = await ipcMark(page);
    await u.research.add.click();
    await u.research.addNote.click();
    const call = await waitForIpc(page, 'research_note_create', { since: mark });
    expect(call.args).toEqual({ title: t('en', 'research.untitledNote') });
    await expect(u.research.kicker).toBeVisible();
    await expect(u.research.kicker).toHaveText(t('en', 'research.kickerNote'));
    const input = page.getByTestId('research-rename-input');
    await expect(input).toBeFocused();
    await expect(input).toHaveValue(t('en', 'research.untitledNote'));
    await page.keyboard.type('Shrine steps');
    await page.keyboard.press('Enter');
    const rename = await waitForIpc(page, 'node_rename', { since: mark });
    expect(rename.args).toMatchObject({ title: 'Shrine steps' });
    await expect(u.research.row('Shrine steps')).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Shrine steps');
  });

  test('another program adding or removing a file updates the rows without a reload; the open file removed leaves the empty desk', async ({ page }) => {
    const u = await openSample(page);
    await page.evaluate(() => ((window as unknown as { __kept: number }).__kept = 7));
    await mock.externalResearch(page, 'research/New.pdf', { b64: FERRY });
    await expect(u.research.row('New')).toBeVisible();
    await openResearch(page, 'New');
    await expect(u.research.view).toHaveAttribute('data-path', 'research/New.pdf');
    await mock.externalResearch(page, 'research/New.pdf', null);
    await expect(u.research.row('New')).toHaveCount(0);
    await expect(u.research.pdf.or(u.research.image).or(u.research.other)).toHaveCount(0);
    await expect(u.editorEmpty.or(page.getByTestId('research-view-empty'))).toBeVisible();
    await page.waitForTimeout(500);
    expect(await page.evaluate(() => (window as unknown as { __kept: number }).__kept)).toBe(7);
  });
});

test.describe('the PDF viewer (#16)', () => {
  test('is lazy: no pdf.js request until a PDF opens, the worker loads once, a second PDF loads nothing new', async ({ page }) => {
    await watchPage(page);
    const net = trackRequests(page);
    const u = await openSample(page);
    await openResearch(page, 'Shiomi map');
    await expect(u.research.image).toBeVisible();
    await mock.externalResearch(page, 'research/Tiny.pdf', { b64: FERRY });
    expect(net.pdfjs(), 'nothing from pdf.js before a PDF is opened').toEqual([]);
    await openPdf(page);
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    const after = net.pdfjs().length;
    expect(after, 'pdf.js loaded').toBeGreaterThan(0);
    expect(net.worker().length, 'the worker is requested once').toBe(1);
    await openResearch(page, 'Shiomi map');
    await openPdf(page, 'Tiny');
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    expect(net.pdfjs().length, 'a second PDF loads nothing new').toBe(after);
    expect(net.worker().length).toBe(1);
  });

  test('opens with the loading status, three pages at fit width (A4 aspect), page 1 painted, "Page 1 of 3"', async ({ page }) => {
    await watchPage(page);
    const u = await openSample(page);
    await openPdf(page);
    expect(await page.evaluate(() => (window as unknown as { __sawLoading: boolean }).__sawLoading), 'the loading status showed').toBe(true);
    await expect(u.research.loading).toHaveCount(0);
    await expect(u.research.page).toHaveCount(3);
    await expect(u.research.pdf).toHaveAttribute('data-pages', '3');
    const p1 = u.research.page.first();
    await expect(p1).toHaveAttribute('data-rendered', 'true');
    const col = await page.getByTestId('research-pdf-column').evaluate((el) => {
      const cs = getComputedStyle(el);
      return el.getBoundingClientRect().width - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
    });
    const box = (await p1.boundingBox())!;
    expect(Math.abs(box.width - col), `page width ${box.width} vs column ${col}`).toBeLessThanOrEqual(1);
    expect(Math.abs(box.height / box.width - 842 / 595)).toBeLessThanOrEqual(0.01);
    expect(await canvasColours(page, 1), 'page 1 is not one flat colour').toBeGreaterThan(2);
    await expect(u.research.pageno).toHaveText(t('en', 'research.pageOf', { n: 1, total: 3 }));
  });

  test('scrolled to the end it reads "Page 3 of 3"', async ({ page }) => {
    const u = await openSample(page);
    await openPdf(page);
    await u.research.pdf.evaluate((el) => (el.scrollTop = el.scrollHeight));
    await expect(u.research.pageno).toHaveText(t('en', 'research.pageOf', { n: 3, total: 3 }));
    await expect(u.research.page.nth(2)).toHaveAttribute('data-rendered', 'true');
  });

  test('a 40-page PDF renders only pages near the viewport (at most 6 at once) and renders a far page when scrolled to it', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalResearch(page, 'research/forty-pages.pdf', { b64: FORTY });
    await openPdf(page, 'forty-pages');
    await expect(u.research.page).toHaveCount(40);
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    expect(await renderedPages(page)).toBeLessThanOrEqual(6);
    expect(await u.research.page.nth(30).getAttribute('data-rendered'), 'a far page is not rendered').toBe('false');
    await page.waitForTimeout(300);
    const near = await u.research.pdf.evaluate((el) => {
      const view = el.getBoundingClientRect();
      return [...el.querySelectorAll<HTMLElement>('[data-testid="research-pdf-page"][data-rendered="true"]')].map((p) => {
        const r = p.getBoundingClientRect();
        return { page: Number(p.dataset.page), gap: Math.max(0, r.top - view.bottom, view.top - r.bottom) };
      });
    });
    const height = await u.research.pdf.evaluate((el) => el.clientHeight);
    for (const p of near) expect(p.gap, `page ${p.page} is rendered ${p.gap} px from the viewport`).toBeLessThanOrEqual(height);
    expect(await u.research.page.nth(3).getAttribute('data-rendered'), 'page 4 is far at the top').toBe('false');
    const seen: number[] = [];
    const h = await u.research.pdf.evaluate((el) => el.clientHeight);
    for (let i = 0; i < 24; i++) {
      await u.research.pdf.evaluate((el, dy) => (el.scrollTop += dy), h * 0.8);
      await page.waitForTimeout(60);
      seen.push(await renderedPages(page));
      expect(seen.at(-1), `rendered pages after step ${i}: ${seen}`).toBeLessThanOrEqual(6);
    }
    await expect.poll(() => renderedPages(page)).toBeGreaterThan(0);
    await u.research.pdf.evaluate((el) => {
      const p = el.querySelector('[data-page="30"]') as HTMLElement;
      el.scrollTop = p.offsetTop - 20;
    });
    await expect(u.research.page.nth(29)).toHaveAttribute('data-rendered', 'true');
    expect(await renderedPages(page)).toBeLessThanOrEqual(6);
    expect(await u.research.page.first().getAttribute('data-rendered'), 'page 1 left the window').toBe('false');
    await expect(u.research.pageno).toHaveText(new RegExp(t('en', 'research.pageOf', { n: '(29|30)', total: 40 })));
  });

  test('zoom steps 50 → 300 % and back, Fit width restores the fit; the page in view stays in view', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalResearch(page, 'research/forty-pages.pdf', { b64: FORTY });
    await openPdf(page, 'forty-pages');
    const fitBox = (await u.research.page.first().boundingBox())!;
    const fitWidth = fitBox.width;
    const percent = async () => Number((await u.research.zoom.innerText()).replace(/\D/g, ''));
    const inView = async (n: number) => {
      const box = (await u.research.page.nth(n - 1).boundingBox())!;
      const view = (await u.research.pdf.boundingBox())!;
      return box.y < view.y + view.height && box.y + box.height > view.y;
    };
    await u.research.pdf.evaluate((el) => {
      const p = el.querySelector('[data-page="5"]') as HTMLElement;
      el.scrollTop = p.offsetTop + 100;
    });
    await expect(u.research.pageno).toHaveText(t('en', 'research.pageOf', { n: 5, total: 40 }));
    const ups: number[] = [await percent()];
    for (let i = 0; i < 20 && (await percent()) < 300; i++) {
      await u.research.zoomIn.click();
      await expect.poll(percent).toBeGreaterThan(ups.at(-1)!);
      ups.push(await percent());
      expect(await inView(5), `page 5 in view at ${ups.at(-1)} %`).toBe(true);
    }
    expect(ups.at(-1)).toBe(300);
    const wide = (await u.research.page.nth(4).boundingBox())!;
    expect(wide.width).toBeGreaterThan(fitWidth * 2);
    expect(Math.abs(wide.x - fitBox.x), `page 5 starts at ${wide.x}, the fitted column at ${fitBox.x}`).toBeLessThanOrEqual(1);
    expect(Math.abs(fitBox.x - (await u.research.title.boundingBox())!.x)).toBeLessThanOrEqual(1);
    const downs: number[] = [300];
    for (let i = 0; i < 20 && (await percent()) > 50; i++) {
      await u.research.zoomOut.click();
      await expect.poll(percent).toBeLessThan(downs.at(-1)!);
      downs.push(await percent());
      expect(await inView(5), `page 5 in view at ${downs.at(-1)} %`).toBe(true);
    }
    expect(downs.at(-1)).toBe(50);
    expect(ups.length, `the steps up: ${ups}`).toBeGreaterThan(3);
    await u.research.fit.click();
    await expect.poll(async () => Math.abs((await u.research.page.first().boundingBox())!.width - fitWidth)).toBeLessThanOrEqual(1);
    expect(await inView(5)).toBe(true);
  });

  test('PageDown, PageUp, End and Home scroll the focused viewer', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalResearch(page, 'research/forty-pages.pdf', { b64: FORTY });
    await openPdf(page, 'forty-pages');
    await u.research.pdf.focus();
    await expect(u.research.pdf).toBeFocused();
    const top = () => u.research.pdf.evaluate((el) => el.scrollTop);
    const h = await u.research.pdf.evaluate((el) => el.clientHeight);
    expect(await top()).toBe(0);
    await page.keyboard.press('PageDown');
    await expect.poll(top).toBeGreaterThan(h * 0.7);
    expect(await top()).toBeLessThanOrEqual(h * 1.05);
    await page.keyboard.press('PageUp');
    await expect.poll(top).toBeLessThan(5);
    await page.keyboard.press('End');
    await expect.poll(() => u.research.pdf.evaluate((el) => el.scrollHeight - el.clientHeight - el.scrollTop)).toBeLessThan(5);
    await expect(u.research.pageno).toHaveText(t('en', 'research.pageOf', { n: 40, total: 40 }));
    await page.keyboard.press('Home');
    await expect.poll(top).toBe(0);
  });

  test('review fix: opened from Contents with Enter, the pages take the keys at once (PageDown, End)', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);
    await u.research.row('Ferry timetable 1989').first().focus();
    await page.keyboard.press('Enter');
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    await expect(u.research.pdf).toBeFocused();
    const top = () => u.research.pdf.evaluate((el) => el.scrollTop);
    await page.keyboard.press('PageDown');
    await expect.poll(top).toBeGreaterThan(100);
    await page.keyboard.press('End');
    await expect(u.research.pageno).toHaveText(t('en', 'research.pageOf', { n: 3, total: 3 }));
  });

  test('review fix: another PDF chosen in Contents leaves the keys on the row', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalResearch(page, 'research/forty-pages.pdf', { b64: FORTY });
    await openPdf(page);
    const row = u.research.row('forty-pages').first();
    await row.focus();
    await page.keyboard.press('Enter');
    await expect(u.research.page).toHaveCount(40);
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    await expect(row).toBeFocused();
  });

  test('review fix: a PDF left for a note and opened again is where it was (page and zoom)', async ({ page }) => {
    const u = await openSample(page);
    await openPdf(page);
    await u.research.zoomIn.click();
    const zoomed = await u.research.zoom.innerText();
    await expect(u.research.fit).toHaveAttribute('aria-pressed', 'false');
    await u.research.pdf.evaluate((el) => {
      const p = el.querySelector('[data-page="2"]') as HTMLElement;
      el.scrollTop = p.offsetTop + 40;
    });
    await expect(u.research.pageno).toHaveText(t('en', 'research.pageOf', { n: 2, total: 3 }));
    const before = await u.research.pdf.evaluate((el) => el.scrollTop);
    await u.research.row('Lantern festival notes').first().click();
    await expect(u.research.desk).toBeVisible();
    await expect(u.research.pdf).toHaveCount(0);
    await u.research.row('Ferry timetable 1989').first().click();
    await expect(u.research.page.nth(1)).toHaveAttribute('data-rendered', 'true');
    await expect(u.research.zoom).toHaveText(zoomed);
    await expect(u.research.fit).toHaveAttribute('aria-pressed', 'false');
    await expect(u.research.pageno).toHaveText(t('en', 'research.pageOf', { n: 2, total: 3 }));
    expect(Math.abs((await u.research.pdf.evaluate((el) => el.scrollTop)) - before)).toBeLessThanOrEqual(2);
    await page.keyboard.press('Control+1');
    await expect(u.research.pdf).toHaveCount(0);
    await u.research.row('Ferry timetable 1989').first().click();
    await expect(u.research.pageno).toHaveText(t('en', 'research.pageOf', { n: 2, total: 3 }));
  });

  test('a broken PDF says so in an alert and logs no error', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalResearch(page, 'research/broken.pdf', { b64: BROKEN });
    await openPdf(page, 'broken').catch(() => undefined);
    await expect(u.research.error).toBeVisible();
    await expect(u.research.error).toHaveText(t('en', 'research.pdfError'));
    await expect(u.research.error).toHaveAttribute('role', 'alert');
    await expect(u.research.loading).toHaveCount(0);
    expect(await axe(page, '[data-testid="research-view"]')).toEqual([]);
  });

  test('no eval, no network: under the app’s CSP no security policy violation, every request to the app, data: or blob:', async ({ page, guard }) => {
    await watchPage(page);
    await withAppCsp(page);
    const net = trackRequests(page);
    const u = await openSample(page);
    await page.evaluate(() => setTimeout('window.__evalRan = true', 0));
    await expect.poll(() => page.evaluate(() => (window as unknown as { __csp: string[] }).__csp.join(' '))).toContain('eval');
    expect(await page.evaluate(() => (window as unknown as { __evalRan?: boolean }).__evalRan)).toBeUndefined();
    await expect.poll(() => guard.issues.some((i) => /Evaluating a string as JavaScript/.test(i.text))).toBe(true);
    guard.clear();
    await page.evaluate(() => ((window as unknown as { __csp: string[] }).__csp.length = 0));
    await openPdf(page);
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    await u.research.pdf.evaluate((el) => (el.scrollTop = el.scrollHeight));
    await expect(u.research.page.nth(2)).toHaveAttribute('data-rendered', 'true');
    expect(await page.evaluate(() => (window as unknown as { __csp: string[] }).__csp)).toEqual([]);
    expect(net.foreign(), 'requests that left the app').toEqual([]);
  });

  test('under frozen Object.prototype and the app CSP, startup, typing, and PDF rendering produce no errors', async ({ page }) => {
    await page.addInitScript(() => Object.freeze(Object.prototype));
    await watchPage(page);
    await withAppCsp(page);
    const u = await openSample(page);
    expect(await page.evaluate(() => Object.isFrozen(Object.prototype))).toBe(true);
    await u.research.row('Lantern festival notes').click();
    await expect(u.editor).toBeVisible();
    const mark = await ipcMark(page);
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' Frozen prototype check.');
    const id = (await mock.research(page)).items.find((i) => i.title === 'Lantern festival notes')!.id;
    const saved = await waitForIpc(page, 'doc_write', {
      since: mark,
      match: (e) => (e.args as { id: string; body: string }).id === id && (e.args as { body: string }).body.includes('Frozen prototype check.'),
    });
    expect((saved.result as { kind: string }).kind).toBe('written');
    await openPdf(page);
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    await u.research.row('Lantern festival notes').click();
    await expect(u.editor).toContainText('Frozen prototype check.');
    expect(await page.evaluate(() => (window as unknown as { __csp: string[] }).__csp)).toEqual([]);
  });

  test('the PDF is read through the asset scheme (convertFileSrc), nothing else', async ({ page }) => {
    await openSample(page);
    await openPdf(page);
    expect(await mock.assetSrcCalls(page)).toContain('research/Ferry timetable 1989.pdf');
  });

  test('a PDF removed by another program while its pages render leaves the empty desk without an error', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalResearch(page, 'research/forty-pages.pdf', { b64: FORTY });
    await openPdf(page, 'forty-pages');
    await mock.externalResearch(page, 'research/forty-pages.pdf', null);
    await expect(u.research.pdf).toHaveCount(0);
    await expect(u.editorEmpty.or(page.getByTestId('research-view-empty'))).toBeVisible();
    await page.waitForTimeout(600);
  });
});

test.describe('pictures, other files and notes (#17)', () => {
  test('a picture is fitted in the desk (never larger than its natural size, aspect kept) and read through the asset scheme', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Shiomi map');
    await expect(u.research.view).toHaveAttribute('data-kind', 'image');
    await expect(u.research.title).toHaveText('Shiomi map');
    const img = u.research.image;
    await expect.poll(() => img.evaluate((e: HTMLImageElement) => e.naturalWidth)).toBe(1200);
    const box = (await img.boundingBox())!;
    const desk = (await u.research.view.boundingBox())!;
    expect(box.width).toBeLessThanOrEqual(1200);
    expect(box.width).toBeLessThanOrEqual(desk.width);
    expect(Math.abs(box.width / box.height - 1.5)).toBeLessThanOrEqual(0.01);
    expect(await mock.assetSrcCalls(page)).toContain('research/Shiomi map.png');
  });

  test('another file kind says Kalem can’t show it, with its name and size', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Interview');
    await expect(u.research.view).toHaveAttribute('data-kind', 'other');
    await expect(u.research.other).toHaveText(t('en', 'research.other'));
    await expect(u.research.title).toHaveText('Interview');
    await expect(u.research.meta).toContainText('64');
    await expect(u.research.large).toHaveCount(0);
  });

  test('alpha.2 U18: a file Kalem can\'t show opens in its own app or shows in its folder', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Interview');
    const path = (await u.research.view.getAttribute('data-path'))!;
    const mark = await ipcMark(page);
    await page.getByTestId('research-open-app').click();
    const opened = await waitForIpc(page, 'research_open', { since: mark });
    expect(opened.args).toEqual({ path });
    await page.getByTestId('research-reveal').click();
    const shown = await waitForIpc(page, 'research_reveal', { since: mark });
    expect(shown.args).toEqual({ path });
    expect(await axe(page, '[data-testid="research-view"]')).toEqual([]);
  });

  test('a file over 20 MB says History does not keep it', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalResearch(page, 'research/Huge archive.docx', { bytes: 21 * MB });
    await openResearch(page, 'Huge archive');
    await expect(u.research.large).toBeVisible();
    await expect(u.research.large).toHaveText(t('en', 'research.large'));
  });

  test('a note opens on the Write desk with its kicker, autosaves with its id, and has no status chip, meter, notes or revision marks', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Lantern festival notes');
    await expect(u.research.desk).toBeVisible();
    await expect(u.research.kicker).toHaveText(t('en', 'research.kickerNote'));
    await expect(u.sceneTitle).toHaveText('Lantern festival notes');
    await expect(u.statusChip).toHaveCount(0);
    await expect(u.targetMeter).toHaveCount(0);
    await expect(page.getByTestId('margin-notes')).toHaveCount(0);
    await expect(u.revision.marks).toHaveCount(0);
    const id = (await mock.research(page)).items.find((i) => i.title === 'Lantern festival notes')!.id!;
    const doc = await cmDoc(page);
    await setCaret(page, doc.length);
    await expect(u.editor).toBeFocused();
    await timers.hold(page, 'editor.autosave');
    const mark = await ipcMark(page);
    await page.keyboard.type('A new line about lanterns.');
    expect(await timers.flush(page, 'editor.autosave')).toBe(1);
    const write = await waitForIpc(page, 'doc_write', { since: mark });
    await timers.release(page, 'editor.autosave');
    expect((write.args as { id: string }).id).toBe(id);
    expect((await mock.disk(page))['research/Lantern festival notes.md']).toContain('A new line about lanterns.');
    await u.sceneTitle.click();
    await page.keyboard.press('Control+a');
    await page.keyboard.type('Festival');
    await page.keyboard.press('Enter');
    const rename = await waitForIpc(page, 'node_rename', { since: mark });
    expect(rename.args).toEqual({ id, title: 'Festival' });
  });

  test('a web clip note shows its kicker, address, fetch date and a copy button; its picture is the editor’s image widget', async ({ page, context }) => {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    const u = await openSample(page);
    await openResearch(page, 'Tōrō nagashi: floating lanterns');
    await expect(u.research.kicker).toHaveText(t('en', 'research.kickerClip'));
    await expect(u.research.source).toBeVisible();
    await expect(u.research.sourceUrl).toHaveText('https://example.org/obon/toro-nagashi');
    await expect(u.research.sourceDate).toContainText('20 Oct 2026');
    await u.research.sourceCopy.click();
    await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe('https://example.org/obon/toro-nagashi');
    await expect(u.image.widget.first()).toHaveAttribute('data-state', 'loaded');
  });
});

test.describe('Indonesian (#22)', () => {
  test.use({ mockConfig: { seed: 'research', settings: { ...SETTINGS, locale: 'id' } } });

  test('the section, its menu, a note and a clip note speak Indonesian', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);
    await expect(u.research.section).toContainText(t('id', 'research.title'));
    expect(t('id', 'research.title')).toBe('Riset');
    await u.research.add.click();
    await expect(u.research.addFiles).toHaveText(t('id', 'research.addFiles'));
    await expect(u.research.addNote).toHaveText(t('id', 'research.addNote'));
    await expect(u.research.addClip).toHaveText(t('id', 'research.addClip'));
    expect(t('id', 'research.addNote')).toBe('Catatan baru');
    expect(t('id', 'research.addClip')).toBe('Kliping halaman web…');
    expect(t('id', 'research.addFiles')).toBe('Tambah file…');
    await page.keyboard.press('Escape');
    await openResearch(page, 'Lantern festival notes');
    await expect(u.research.kicker).toHaveText(t('id', 'research.kickerNote'));
    await openResearch(page, 'Tōrō nagashi: floating lanterns');
    await expect(u.research.kicker).toHaveText(t('id', 'research.kickerClip'));
    await expect(u.research.sourceDate).toContainText('20');
    await expect(u.research.sourceDate).toContainText(/Okt/i);
  });

  test('the viewer speaks Indonesian', async ({ page }) => {
    const u = await openSample(page);
    await openPdf(page);
    await expect(u.research.pageno).toHaveText(t('id', 'research.pageOf', { n: 1, total: 3 }));
    await expect(u.research.fit).toHaveText(t('id', 'research.fit'));
    await openResearch(page, 'Interview');
    await expect(u.research.other).toHaveText(t('id', 'research.other'));
  });

  test.describe('the empty hint', () => {
    test.use({ mockConfig: { seed: 'mockup', settings: { ...SETTINGS, locale: 'id' } } });
    test('speaks Indonesian', async ({ page }) => {
      const u = await openSample(page);
      await expect(u.research.empty).toHaveText(t('id', 'research.empty'));
    });
  });
});

test.describe('axe (#23)', () => {
  test('Contents with the Research section: rows, a row menu', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);
    expect(await axe(page, '[data-testid="research-section"]')).toEqual([]);
    await u.research.row('Shiomi map').focus();
    await page.keyboard.press('Shift+F10');
    await expect(u.research.menu).toBeVisible();
    expect(await axe(page)).toEqual([]);
  });

  test('the Research view: PDF, picture, other file', async ({ page }) => {
    const u = await openSample(page);
    await openPdf(page);
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    expect(await axe(page, '[data-testid="research-view"]')).toEqual([]);
    await openResearch(page, 'Shiomi map');
    await expect(u.research.image).toBeVisible();
    expect(await axe(page, '[data-testid="research-view"]')).toEqual([]);
    await openResearch(page, 'Interview');
    expect(await axe(page, '[data-testid="research-view"]')).toEqual([]);
  });

  test('a research note and a clip note', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Lantern festival notes');
    await expect(u.research.kicker).toBeVisible();
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);
    await openResearch(page, 'Tōrō nagashi: floating lanterns');
    await expect(u.research.source).toBeVisible();
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);
  });

  test.describe('the empty hint', () => {
    test.use({ mockConfig: { seed: 'mockup', settings: SETTINGS } });
    test('has no violations', async ({ page }) => {
      const u = await openSample(page);
      await expect(u.research.empty).toBeVisible();
      expect(await axe(page, '[data-testid="research-section"]')).toEqual([]);
    });
  });
});

test.describe('no animation (#24)', { tag: '@motion' }, () => {
  test('opening a row’s menu and rendering a PDF page leave no running animation', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);
    await u.research.row('Shiomi map').focus();
    await page.keyboard.press('Shift+F10');
    await expect(u.research.menu).toBeVisible();
    const running = () => page.evaluate(() => document.getAnimations().filter((a) => a.playState === 'running').map((a) => (a as CSSAnimation).animationName ?? a.constructor.name));
    await expect.poll(running).toEqual([]);
    await page.keyboard.press('Escape');
    await openPdf(page);
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    await expect.poll(running).toEqual([]);
  });
});
