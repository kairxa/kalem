import { fileURLToPath } from 'node:url';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock, waitForIpc } from '../helpers/ipc';
import { CAST, openEntry, openNames, openSample } from '../helpers/ui';

const FIXTURE_PORTRAIT = fileURLToPath(new URL('../fixtures/images/lanterns-1600x900.png', import.meta.url));

test.describe('Cast & World gallery and Codex portraits', () => {
  test('browses Cast & World in Grid and List modes, filters, searches, and navigates to Folio and back', async ({ page }) => {
    const u = await openSample(page);
    await page.getByTestId('codex-browse').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();
    await expect(page.getByTestId('cast-card')).toHaveCount(7);

    await page.getByTestId('cast-filter').filter({ hasText: 'Places' }).click();
    await expect(page.getByTestId('cast-card')).toHaveCount(2);

    await page.getByTestId('cast-filter-all').click();
    await expect(page.getByTestId('cast-card')).toHaveCount(7);

    await page.getByTestId('cast-search').fill('ferryman');
    await expect(page.getByTestId('cast-card')).toHaveCount(1);
    await expect(page.getByTestId('cast-card').first()).toContainText('Tokio');

    await page.getByTestId('cast-search').fill('nonexistent-xyz');
    await expect(page.getByTestId('cast-no-matches')).toBeVisible();

    await page.getByTestId('cast-search').fill('');
    await page.getByTestId('cast-layout-list').click();
    await expect(page.getByTestId('cast-list-row')).toHaveCount(7);

    await page.getByTestId('cast-list-row').filter({ hasText: 'Mara Kisaragi' }).click();
    await expect(u.sceneTitle).toHaveText('Mara Kisaragi');
    await expect(page.getByTestId('entry-portrait')).toBeVisible();

    const onDisk = page.getByTestId('entry-on-disk');
    await expect(onDisk).not.toHaveAttribute('open');
    await onDisk.locator('summary').click();
    await expect(onDisk).toHaveAttribute('open', '');
    await expect(onDisk).toContainText('codex/characters/Mara Kisaragi.md');

    await page.getByTestId('entry-back-cast').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();
  });

  test('uploads a portrait, adjusts focal point, persists on disk, counts asset refs, and removes cleanly', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Mara Kisaragi');

    await page.getByTestId('entry-portrait-input').setInputFiles(FIXTURE_PORTRAIT);
    await waitForIpc(page, 'codex_set');
    await expect(page.getByTestId('entry-portrait').getByTestId('codex-portrait')).toHaveAttribute('data-has-image', 'true');
    await expect(page.getByTestId('entry-portrait').locator('img')).toBeVisible();
    await expect(u.codexRowId(CAST.mara).getByTestId('codex-portrait')).toHaveAttribute('data-has-image', 'true');

    const diskAfterAdd = (await mock.disk(page))['codex/characters/Mara Kisaragi.md'];
    expect(diskAfterAdd).toContain('\nportrait: _assets/');
    expect(diskAfterAdd).toContain('portrait_focus: [0.5, 0.22]');

    await page.getByTestId('entry-portrait-adjust').click();
    const pad = page.getByTestId('entry-portrait-focus-pad');
    await expect(pad).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await page.getByTestId('entry-portrait-focus-cancel').click();
    await expect(pad).toBeHidden();
    expect((await mock.disk(page))['codex/characters/Mara Kisaragi.md']).toContain('portrait_focus: [0.5, 0.22]');

    await page.getByTestId('entry-portrait-adjust').click();
    await expect(pad).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowDown');
    await page.getByTestId('entry-portrait-focus-done').click();
    await waitForIpc(page, 'codex_set');

    const diskAfterFocus = (await mock.disk(page))['codex/characters/Mara Kisaragi.md'];
    expect(diskAfterFocus).toContain('portrait_focus: [0.55, 0.27]');

    await page.getByTestId('entry-back-cast').click();
    const maraCard = page.locator('[data-testid="cast-card"][data-entry-id="maraksrg"]');
    await expect(maraCard.getByTestId('codex-portrait')).toHaveAttribute('data-has-image', 'true');
    await expect(maraCard.locator('img')).toBeVisible();

    await maraCard.click();
    await page.getByTestId('entry-portrait-remove').click();
    await waitForIpc(page, 'codex_set');
    await expect(page.getByTestId('entry-portrait').getByTestId('codex-portrait')).toHaveAttribute('data-has-image', 'false');

    const diskAfterRemove = (await mock.disk(page))['codex/characters/Mara Kisaragi.md'];
    expect(diskAfterRemove).not.toContain('portrait:');
    expect(diskAfterRemove).not.toContain('portrait_focus:');
  });

  test('maps pointer focus coordinates using EXIF-oriented dimensions on rotated JPEGs', async ({ page }) => {
    await openSample(page);
    await openEntry(page, 'Mara Kisaragi');

    const rotatedJpeg = await page.evaluate(async () => {
      const c = document.createElement('canvas');
      c.width = 240;
      c.height = 120;
      const ctx = c.getContext('2d')!;
      ctx.fillStyle = '#334466';
      ctx.fillRect(0, 0, 240, 120);
      const blob = await new Promise<Blob>((resolve) => c.toBlob((b) => resolve(b!), 'image/jpeg', 0.9));
      const raw = new Uint8Array(await blob.arrayBuffer());
      const exifApp1 = new Uint8Array([
        0xff, 0xe1, 0x00, 0x22,
        0x45, 0x78, 0x69, 0x66, 0x00, 0x00,
        0x4d, 0x4d, 0x00, 0x2a, 0x00, 0x00, 0x00, 0x08,
        0x00, 0x01,
        0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00,
      ]);
      const out = new Uint8Array(raw.length + exifApp1.length);
      out.set(raw.slice(0, 2), 0);
      out.set(exifApp1, 2);
      out.set(raw.slice(2), 2 + exifApp1.length);
      return Array.from(out);
    });

    await page.getByTestId('entry-portrait-input').setInputFiles({
      name: 'rotated-portrait.jpg',
      mimeType: 'image/jpeg',
      buffer: Buffer.from(rotatedJpeg),
    });
    await waitForIpc(page, 'codex_set');
    const img = page.getByTestId('entry-portrait').locator('img');
    await expect(img).toBeVisible();
    await expect.poll(() => img.evaluate((el: HTMLImageElement) => [el.naturalWidth, el.naturalHeight])).toEqual([120, 240]);

    await page.getByTestId('entry-portrait-adjust').click();
    const pad = page.getByTestId('entry-portrait-focus-pad');
    const pinTop = await pad.locator('.pin').evaluate((el: HTMLElement) => parseFloat(el.style.top));
    expect(pinTop).toBeGreaterThan(20);
    expect(pinTop).toBeLessThan(24);
    const box = (await pad.boundingBox())!;
    await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.1);
    await page.getByTestId('entry-portrait-focus-done').click();
    await waitForIpc(page, 'codex_set');

    const disk = (await mock.disk(page))['codex/characters/Mara Kisaragi.md'];
    const m = /portrait_focus:\s*\[([0-9.]+),\s*([0-9.]+)\]/.exec(disk);
    expect(m).not.toBeNull();
    expect(Number(m![1])).toBeGreaterThan(0.45);
    expect(Number(m![1])).toBeLessThan(0.55);
    expect(Number(m![2])).toBeGreaterThan(0.05);
    expect(Number(m![2])).toBeLessThan(0.16);
  });

  test('shows missing-portrait notice and monogram fallback when referenced asset is absent', async ({ page }) => {
    await openSample(page);
    const before = (await mock.disk(page))['codex/characters/Tokio.md'];
    await mock.externalCodexEdit(
      page,
      'codex/characters/Tokio.md',
      before.replace('kind: character\n', 'kind: character\nportrait: _assets/gone.png\n'),
    );
    await openEntry(page, 'Tokio');
    await expect(page.getByTestId('entry-portrait-missing')).toBeVisible();
    await expect(page.getByTestId('entry-portrait').getByTestId('codex-portrait')).toHaveAttribute('data-has-image', 'false');
  });

  for (const theme of ['dark', 'light'] as const) {
    test.describe(`a11y (${theme})`, () => {
      test.use({ mockConfig: { settings: { theme } } });

      test('Cast gallery, Entry Folio, and Names slips pass axe', async ({ page }) => {
        await openSample(page);
        await page.getByTestId('codex-browse').click();
        await expect(page.getByTestId('codex-view')).toBeVisible();
        expect(await axe(page, '[data-testid="codex-view"]')).toEqual([]);

        await page.getByTestId('cast-layout-list').click();
        await expect(page.getByTestId('cast-list').first()).toBeVisible();
        expect(await axe(page, '[data-testid="codex-view"]')).toEqual([]);

        await openEntry(page, 'Mara Kisaragi');
        expect(await axe(page, '[data-testid="entry-fields"]')).toEqual([]);

        await openNames(page);
        expect(await axe(page, '[data-testid="names-view"]')).toEqual([]);
      });
    });
  }
});
