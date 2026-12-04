import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import type { Locator, Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { MOCK_IMAGES } from '../helpers/images';
import { appCalls, ipcCalls, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { cmDoc, openResearch, openSample, openScene, setCaret, showResearch } from '../helpers/ui';

const fixtures = join(dirname(fileURLToPath(import.meta.url)), '../fixtures/research');
const SETTINGS = { hintsSeen: ['bubble'] };
test.use({ mockConfig: { seed: 'research', settings: SETTINGS } });

const URL_ = 'https://example.org/obon';
const TITLE = 'Tōrō nagashi: floating lanterns';
const ARTICLE = [
  'Tōrō nagashi is the custom of floating paper lanterns down a river at the end of Obon.',
  '![Lanterns](https://example.org/img/a.png)',
  'Each lantern carries a name.',
  '![Boats](https://example.org/img/b.png)',
  '',
].join('\n\n');
const FAILURES = ['bad_url', 'offline', 'timeout', 'tls', 'http', 'too_large', 'unsupported', 'redirect', 'no_article', 'cancelled'] as const;

async function article(page: Page, url = URL_, over: Record<string, unknown> = {}) {
  await mock.webPage(page, url, {
    title: TITLE,
    markdown: ARTICLE,
    byline: 'A. Writer',
    site: 'Example',
    images: [
      { src: 'https://example.org/img/a.png', b64: MOCK_IMAGES.small.b64 },
      { src: 'https://example.org/img/b.png', b64: MOCK_IMAGES.wide.b64 },
    ],
    ...over,
  });
}

async function openClip(page: Page, prep: () => Promise<unknown> = async () => undefined) {
  const u = await openSample(page);
  await prep();
  await showResearch(page);
  await u.research.add.click();
  await u.research.addClip.click();
  await expect(u.clip.sheet).toBeVisible();
  return u;
}

async function typeUrl(page: Page, url: string) {
  await expect(page.getByTestId('clip-url'), 'the address has the keys').toBeFocused();
  await page.keyboard.press('Control+a');
  await page.keyboard.type(url);
}

const pasteOn = (loc: Locator, text: string) =>
  loc.evaluate((el, value) => {
    const dt = new DataTransfer();
    dt.setData('text/plain', value);
    el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
  }, text);

async function dropLink(page: Page, target: Locator, url: string) {
  const b = (await target.boundingBox())!;
  const at = { x: b.x + b.width / 2, y: b.y + Math.min(b.height / 2, 30) };
  await page.evaluate(
    ({ x, y, link }) => {
      const dt = new DataTransfer();
      dt.setData('text/uri-list', link);
      dt.setData('text/plain', link);
      const el = document.elementFromPoint(x, y)!;
      for (const type of ['dragenter', 'dragover']) el.dispatchEvent(new DragEvent(type, { dataTransfer: dt, bubbles: true, cancelable: true, clientX: x, clientY: y }));
      el.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true, clientX: x, clientY: y }));
    },
    { ...at, link: url },
  );
}

test.describe('the clip sheet (#21)', () => {
  test('opens with the focus in the address; Clip needs an http(s) address', async ({ page }) => {
    const u = await openClip(page);
    await expect(u.clip.url).toBeFocused();
    await expect(u.clip.sheet).toHaveAttribute('role', 'dialog');
    await expect(u.clip.sheet).toHaveAttribute('aria-modal', 'true');
    await expect(u.clip.images).toBeChecked();
    await expect(u.clip.run).toBeDisabled();
    for (const bad of ['example.org', 'ftp://x', 'www.example.org/obon', 'https:/', 'hello world']) {
      await u.clip.url.fill(bad);
      await expect(u.clip.run, bad).toBeDisabled();
    }
    await u.clip.url.fill('');
    await expect(u.clip.run).toBeDisabled();
    await u.clip.url.fill(URL_);
    await expect(u.clip.run).toBeEnabled();
    await u.clip.url.fill('http://example.org/a');
    await expect(u.clip.run).toBeEnabled();
  });

  test('Enter clips: one web_clip(url, true, job); while it runs the sheet says so; on success it closes, tells what was saved and opens the note', async ({ page }) => {
    const u = await openClip(page, () => article(page));
    await mock.holdClip(page);
    await typeUrl(page, URL_);
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    void mark;
    await expect.poll(async () => (await mock.webClips(page)).length).toBe(1);
    const asked = (await mock.webClips(page))[0];
    expect(asked).toMatchObject({ url: URL_, images: true, cancelled: false });
    expect(typeof asked.job).toBe('number');
    await expect(u.clip.progress).toHaveText(t('en', 'clip.progress'));
    await expect(u.clip.url).not.toBeEditable();
    await expect(u.clip.cancel).toBeEnabled();
    await expect(u.clip.run).toBeDisabled();
    await mock.releaseClip(page);
    await expect(u.clip.sheet).toBeHidden();
    const toast = u.toasts.filter({ hasText: t('en', 'clip.done', { title: TITLE }) });
    await expect(toast).toBeVisible();
    await expect(toast).toContainText(t('en', 'clip.pictures', { n: 2 }));
    await expect(u.research.kicker).toHaveText(t('en', 'research.kickerClip'));
    await expect(u.research.row(TITLE).last()).toHaveAttribute('aria-current', 'true');
    expect((await ipcCalls(page, 'web_clip')).length).toBe(1);
    const path = (await mock.research(page)).items.find((i) => i.source === URL_)!.path;
    const text = (await mock.disk(page))[path];
    expect(text).toMatch(/^---\nid: \S+\ntitle: .*\nsource: https:\/\/example\.org\/obon\nfetched: \S+\nbyline: A\. Writer\nsite: Example\n---\n/);
    expect(text).toMatch(/!\[Lanterns\]\(\.\.\/_assets\/a-[0-9a-f]{12}\.png\)/);
    expect((await mock.assets(page)).length).toBeGreaterThanOrEqual(2);
  });

  test('"Save the pictures" off sends images: false', async ({ page }) => {
    const u = await openClip(page, () => article(page));
    await typeUrl(page, URL_);
    await u.clip.images.uncheck();
    await u.clip.run.click();
    await expect(u.clip.sheet).toBeHidden();
    expect((await mock.webClips(page))[0]).toMatchObject({ images: false });
    expect(await mock.assets(page)).toHaveLength(1);
  });

  test('Cancel sends web_clip_cancel(job), puts the sheet back to its form, and a later answer saves nothing', async ({ page }) => {
    const u = await openClip(page, () => article(page));
    await mock.holdClip(page);
    await typeUrl(page, URL_);
    await u.clip.run.click();
    await expect.poll(async () => (await mock.webClips(page)).length).toBe(1);
    const before = await mock.research(page);
    const mark = await ipcMark(page);
    await u.clip.cancel.click();
    const cancel = await waitForIpc(page, 'web_clip_cancel', { since: mark });
    expect(cancel.args).toEqual({ job: (await mock.webClips(page))[0].job });
    await expect(u.clip.progress).toHaveCount(0);
    await expect(u.clip.run).toBeEnabled();
    await expect(u.clip.url).toBeEditable();
    await expect(u.clip.url).toBeFocused();
    await mock.releaseClip(page);
    await page.waitForTimeout(400);
    expect(await mock.research(page), 'nothing new in Research').toEqual(before);
    await expect(u.clip.sheet).toBeVisible();
    await expect(u.toasts.filter({ hasText: t('en', 'clip.done', { title: TITLE }) })).toHaveCount(0);
    await expect(u.clip.error).toHaveCount(0);
  });

  test('Esc while it runs is a cancel; Esc when idle closes the sheet and the focus goes back to +', async ({ page }) => {
    const u = await openClip(page, () => article(page));
    await mock.holdClip(page);
    await typeUrl(page, URL_);
    await u.clip.run.click();
    await expect.poll(async () => (await mock.webClips(page)).length).toBe(1);
    const mark = await ipcMark(page);
    await page.keyboard.press('Escape');
    await waitForIpc(page, 'web_clip_cancel', { since: mark });
    await expect(u.clip.sheet).toBeVisible();
    await expect(u.clip.run).toBeEnabled();
    await mock.releaseClip(page);
    await page.keyboard.press('Escape');
    await expect(u.clip.sheet).toBeHidden();
    await expect(u.research.add).toBeFocused();
  });

  test('× closes it when idle, and the focus goes back to the opener', async ({ page }) => {
    const u = await openClip(page);
    await u.clip.close.click();
    await expect(u.clip.sheet).toBeHidden();
    await expect(u.research.add).toBeFocused();
  });

  test('the focus is trapped: Tab and Shift+Tab cycle inside the sheet', async ({ page }) => {
    await openClip(page);
    await typeUrl(page, URL_);
    const inside = () => page.evaluate(() => !!document.activeElement?.closest('[data-testid="clip-sheet"]'));
    for (let i = 0; i < 9; i++) {
      await page.keyboard.press('Tab');
      expect(await inside(), `after Tab #${i + 1}`).toBe(true);
    }
    for (let i = 0; i < 9; i++) {
      await page.keyboard.press('Shift+Tab');
      expect(await inside(), `after Shift+Tab #${i + 1}`).toBe(true);
    }
  });

  test.describe('the detail shows only an HTTP code or a page type, never a connection error\'s text', () => {
    const cases: [(typeof FAILURES)[number], string, string | null][] = [
      ['offline', 'error sending request: tcp connect error (os error 10061)', null],
      ['tls', 'invalid peer certificate: UnknownIssuer', null],
      ['timeout', 'operation timed out', null],
      ['http', '404', '404'],
      ['unsupported', 'application/zip', 'application/zip'],
    ];
    for (const [failure, detail, shown] of cases) {
      test(failure, async ({ page }) => {
        const u = await openClip(page, () => mock.webPage(page, URL_, { failure, detail }));
        await typeUrl(page, URL_);
        await u.clip.run.click();
        await expect(u.clip.error).toHaveAttribute('data-reason', failure);
        const box = page.getByTestId('clip-error-detail');
        if (shown === null) await expect(box).toHaveCount(0);
        else await expect(box).toHaveText(shown);
        if (shown === null) await expect(u.clip.sheet).not.toContainText(detail);
      });
    }
  });

  test.describe('every failure says why and offers the offline fallback', () => {
    for (const reason of FAILURES) {
      test(`${reason}`, async ({ page }) => {
        const url = reason === 'bad_url' ? 'http://user:pw@example.org/' : URL_;
        const u = await openClip(page, async () => {
          if (reason !== 'bad_url') await mock.webPage(page, url, { failure: reason, detail: reason === 'http' ? '404' : null });
        });
        await typeUrl(page, url);
        await u.clip.run.click();
        await expect(u.clip.error).toBeVisible();
        await expect(u.clip.error).toHaveAttribute('data-reason', reason);
        await expect(u.clip.error).toHaveText(t('en', `clip.why.${reason}`));
        await expect(u.clip.error).toHaveAttribute('role', 'alert');
        if (reason === 'bad_url') {
          await expect(u.clip.fallback).toHaveCount(0);
          return;
        }
        await expect(u.clip.fallback).toBeVisible();
        await expect(u.clip.title).toHaveValue('example.org');
        await expect(u.clip.text).toBeFocused();
        await expect(u.clip.saveText).toBeDisabled();
        await page.keyboard.type('The lanterns drift out at dusk.\nOne for every name.');
        await expect(u.clip.saveText).toBeEnabled();
        const mark = await ipcMark(page);
        await u.clip.saveText.click();
        const call = await waitForIpc(page, 'web_clip_text', { since: mark });
        expect(call.args).toEqual({ url, title: 'example.org', text: 'The lanterns drift out at dusk.\nOne for every name.' });
        expect((await ipcCalls(page, 'web_clip_text')).length).toBe(1);
        await expect(u.clip.sheet).toBeHidden();
        await expect(u.research.desk).toBeVisible();
        await expect(u.research.kicker).toHaveText(t('en', 'research.kickerClip'));
        const saved = (await mock.research(page)).items.find((i) => i.title === 'example.org')!;
        expect(saved.source).toBe(url);
        expect((await mock.disk(page))[saved.path]).toContain('One for every name.');
      });
    }
  });

  test('review fix: after a passing failure (offline) the fallback keeps "Try again"; it fetches again and can succeed', async ({ page }) => {
    const u = await openClip(page);
    await typeUrl(page, URL_);
    await page.keyboard.press('Enter');
    await expect(u.clip.error).toHaveAttribute('data-reason', 'offline');
    await expect(u.clip.fallback).toBeVisible();
    await expect(u.clip.run).toHaveText(t('en', 'clip.retry'));
    await expect(u.clip.run).toBeEnabled();
    await article(page);
    await u.clip.run.click();
    await expect(u.clip.sheet).toBeHidden();
    await expect(u.toasts.filter({ hasText: t('en', 'clip.done', { title: TITLE }) })).toBeVisible();
    expect((await ipcCalls(page, 'web_clip')).map((c) => (c.args as { url: string }).url)).toEqual([URL_, URL_]);
  });

  test('review fix: a failure that won’t pass by itself (tls, a 404) offers no "Try again"', async ({ page }) => {
    const u = await openClip(page, () => mock.webPage(page, URL_, { failure: 'http', detail: '404' }));
    await typeUrl(page, URL_);
    await page.keyboard.press('Enter');
    await expect(u.clip.fallback).toBeVisible();
    await expect(u.clip.run).toHaveCount(0);
  });

  test('review fix: closed with pasted text waiting (Esc), the sheet comes back with that text', async ({ page }) => {
    const u = await openClip(page);
    await typeUrl(page, URL_);
    await page.keyboard.press('Enter');
    await expect(u.clip.text).toBeFocused();
    await page.keyboard.type('The lanterns drift out at dusk.');
    await page.keyboard.press('Escape');
    await expect(u.clip.sheet).toBeHidden();
    await u.research.add.click();
    await u.research.addClip.click();
    await expect(u.clip.sheet).toBeVisible();
    await expect(u.clip.text).toHaveValue('The lanterns drift out at dusk.');
    await expect(u.clip.url).toHaveValue(URL_);
    await expect(u.clip.title).toHaveValue('example.org');
    await expect(u.clip.error).toHaveAttribute('data-reason', 'offline');
    await u.clip.saveText.click();
    await expect(u.clip.sheet).toBeHidden();
    await u.research.add.click();
    await u.research.addClip.click();
    await expect(u.clip.url).toHaveValue('');
    await expect(u.clip.fallback).toHaveCount(0);
  });

  test('"Paste the text instead" goes to the fallback without fetching; Save needs some text', async ({ page }) => {
    const u = await openClip(page);
    await expect(u.clip.offline).toBeVisible();
    await expect(u.clip.offline).toHaveText(t('en', 'clip.offline'));
    await u.clip.offline.click();
    await expect(u.clip.fallback).toBeVisible();
    await expect(u.clip.text).toBeFocused();
    await expect(u.clip.saveText).toBeDisabled();
    await page.keyboard.type('   ');
    await expect(u.clip.saveText, 'blank text is no text').toBeDisabled();
    await u.clip.title.fill('My notes');
    await page.keyboard.press('Shift+Tab');
    await u.clip.text.fill('Some pasted words.');
    await expect(u.clip.saveText).toBeEnabled();
    expect(await ipcCalls(page, 'web_clip')).toEqual([]);
    expect(await mock.webClips(page)).toEqual([]);
    await u.clip.saveText.click();
    const call = await waitForIpc(page, 'web_clip_text');
    expect(call.args).toMatchObject({ url: '', title: 'My notes', text: 'Some pasted words.' });
    expect((await mock.disk(page))['research/My notes.md']).not.toContain('source:');
  });

  test('a PDF answer opens the Research view on it with "Saved “<name>” to Research"', async ({ page }) => {
    const u = await openClip(page, () =>
      mock.webPage(page, 'https://example.org/files/Dock%20plan.pdf', { type: 'application/pdf', b64: readFileSync(join(fixtures, 'tiny.pdf')).toString('base64') }),
    );
    await typeUrl(page, 'https://example.org/files/Dock%20plan.pdf');
    await u.clip.run.click();
    await expect(u.clip.sheet).toBeHidden();
    await expect(u.research.view).toHaveAttribute('data-kind', 'pdf');
    await expect(u.research.view).toHaveAttribute('data-path', 'research/Dock plan.pdf');
    await expect(u.toasts.filter({ hasText: t('en', 'clip.savedFile', { name: 'Dock plan.pdf' }) })).toBeVisible();
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
  });

  test('a picture answer is an image in Research', async ({ page }) => {
    const u = await openClip(page, () => mock.webPage(page, 'https://example.org/maps/harbour.png', { type: 'image/png', b64: MOCK_IMAGES.small.b64 }));
    await typeUrl(page, 'https://example.org/maps/harbour.png');
    await u.clip.run.click();
    await expect(u.research.view).toHaveAttribute('data-kind', 'image');
    await expect(u.research.view).toHaveAttribute('data-path', 'research/harbour.png');
  });
});

test.describe('pasting and dropping an address (#21)', () => {
  test('Ctrl+V of an address with the focus in the Research section opens the sheet and starts at once', async ({ page }) => {
    const u = await openSample(page);
    await article(page);
    await showResearch(page);
    await mock.holdClip(page);
    await u.research.rows.first().focus();
    await pasteOn(u.research.rows.first(), URL_);
    await expect(u.clip.sheet).toBeVisible();
    await expect(u.clip.url).toHaveValue(URL_);
    await expect(u.clip.progress).toBeVisible();
    await expect.poll(async () => (await mock.webClips(page)).length).toBe(1);
    expect((await mock.webClips(page))[0]).toMatchObject({ url: URL_, images: true });
    await mock.releaseClip(page);
    await expect(u.clip.sheet).toBeHidden();
    await expect(u.research.kicker).toHaveText(t('en', 'research.kickerClip'));
  });

  test('pasting on the Research view starts a clip too', async ({ page }) => {
    const u = await openSample(page);
    await article(page);
    await openResearch(page, 'Interview');
    await expect(u.research.view).toBeVisible();
    await pasteOn(u.research.view, URL_);
    await expect.poll(async () => (await mock.webClips(page)).length).toBe(1);
  });

  test('pasting text that is not an address does nothing', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);
    await u.research.rows.first().focus();
    await pasteOn(u.research.rows.first(), 'hello there');
    await pasteOn(u.research.rows.first(), 'two words https://example.org/x');
    await page.waitForTimeout(300);
    await expect(u.clip.sheet).toHaveCount(0);
    expect(await mock.webClips(page)).toEqual([]);
  });

  test('an address pasted into the editor is ordinary text: bytes on disk, no sheet', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const doc = await cmDoc(page);
    await setCaret(page, doc.length);
    await expect(u.editor).toBeFocused();
    await pasteOn(u.editor, URL_);
    await expect(u.clip.sheet).toHaveCount(0);
    await expect.poll(() => cmDoc(page)).toContain(URL_);
    await expect.poll(async () => (await mock.body(page, 'Platform at Dusk')) ?? '', { timeout: 4000 }).toContain(URL_);
    expect(await mock.webClips(page)).toEqual([]);
  });

  test('dropping a link on the Research section does the same', async ({ page }) => {
    const u = await openSample(page);
    await article(page);
    await showResearch(page);
    await mock.holdClip(page);
    await dropLink(page, u.research.section, URL_);
    await expect(u.clip.sheet).toBeVisible();
    await expect(u.clip.url).toHaveValue(URL_);
    await expect.poll(async () => (await mock.webClips(page)).length).toBe(1);
    expect((await mock.webClips(page))[0].url).toBe(URL_);
    await mock.releaseClip(page);
    await expect(u.clip.sheet).toBeHidden();
  });

  test('dropping something that is not a link or a file does nothing', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);
    await dropLink(page, u.research.section, 'not an address');
    await page.waitForTimeout(300);
    await expect(u.clip.sheet).toHaveCount(0);
    expect(await mock.webClips(page)).toEqual([]);
  });
});

test.describe('races (#21)', () => {
  test('holdClip, then cancel, then release: nothing is saved and the row list is unchanged', async ({ page }) => {
    const u = await openClip(page, () => article(page));
    const before = await mock.research(page);
    await mock.holdClip(page);
    await typeUrl(page, URL_);
    await u.clip.run.click();
    await expect.poll(async () => (await mock.webClips(page)).length).toBe(1);
    await u.clip.cancel.click();
    await mock.releaseClip(page);
    await expect.poll(async () => (await mock.webClips(page))[0].cancelled).toBe(true);
    await page.waitForTimeout(400);
    expect(await mock.research(page)).toEqual(before);
    expect(Object.keys(await mock.disk(page)).filter((k) => k.startsWith('research/'))).toHaveLength(2);
  });

  test('a clip failing while the sheet is closed by Esc does not reopen it', async ({ page }) => {
    const u = await openClip(page);
    await typeUrl(page, URL_);
    await u.clip.run.click();
    await expect(u.clip.error).toHaveAttribute('data-reason', 'offline');
    await page.keyboard.press('Escape');
    await expect(u.clip.sheet).toBeHidden();
    await page.waitForTimeout(300);
    await expect(u.clip.sheet).toHaveCount(0);
    expect((await appCalls(page)).filter((c) => c.cmd === 'web_clip_text')).toEqual([]);
  });
});

test.describe('Indonesian (#21, #22)', () => {
  test.use({ mockConfig: { seed: 'research', settings: { ...SETTINGS, locale: 'id' } } });

  test('the sheet, its progress and an error speak Indonesian', async ({ page }) => {
    const u = await openClip(page, () => article(page, URL_, { failure: 'tls' }));
    await expect(u.clip.sheet).toContainText(t('id', 'clip.title'));
    await expect(u.clip.run).toHaveText(t('id', 'clip.run'));
    await expect(u.clip.offline).toHaveText(t('id', 'clip.offline'));
    expect(t('id', 'clip.offline')).toBe('Tempel teksnya saja');
    await mock.holdClip(page);
    await typeUrl(page, URL_);
    await u.clip.run.click();
    await expect(u.clip.progress).toHaveText(t('id', 'clip.progress'));
    await expect(u.clip.cancel).toHaveText(t('id', 'clip.cancel'));
    await mock.releaseClip(page);
    await expect(u.clip.error).toHaveText(t('id', 'clip.why.tls'));
    await expect(u.clip.fallback).toBeVisible();
    await expect(u.clip.saveText).toHaveText(t('id', 'clip.saveText'));
  });

  test('a clipped article’s toast is in Indonesian', async ({ page }) => {
    const u = await openClip(page, () => article(page));
    await typeUrl(page, URL_);
    await u.clip.run.click();
    await expect(u.toasts.filter({ hasText: t('id', 'clip.done', { title: TITLE }) })).toBeVisible();
  });
});

test.describe('axe (#23)', () => {
  test('the sheet: form, running, error with the fallback', async ({ page }) => {
    const u = await openClip(page, () => article(page));
    expect(await axe(page, '[data-testid="clip-sheet"]')).toEqual([]);
    await mock.holdClip(page);
    await typeUrl(page, URL_);
    await u.clip.run.click();
    await expect(u.clip.progress).toBeVisible();
    expect(await axe(page, '[data-testid="clip-sheet"]')).toEqual([]);
    await u.clip.cancel.click();
    await mock.releaseClip(page);
    await typeUrl(page, 'https://example.org/missing');
    await u.clip.run.click();
    await expect(u.clip.error).toHaveAttribute('data-reason', 'offline');
    await expect(u.clip.fallback).toBeVisible();
    expect(await axe(page, '[data-testid="clip-sheet"]')).toEqual([]);
  });
});
