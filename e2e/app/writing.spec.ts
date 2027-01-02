import type { Page } from '@playwright/test';

import { MOCK_SYSTEM_FONTS } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { appCalls, callsSince, ipcCalls, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { chooseFont, openFontList, openSample, openScene, openSettings, openWriting, settled, ui } from '../helpers/ui';

const BUNDLED = ['literata', 'plex-sans', 'plex-mono', 'atkinson'];

async function faces(page: Page) {
  return page.evaluate(() => {
    const cs = (sel: string) => getComputedStyle(document.querySelector(sel)!);
    const content = cs('[data-testid="editor-host"] .cm-content');
    return {
      prose: content.fontFamily,
      size: parseFloat(content.fontSize),
      lineHeight: parseFloat(content.lineHeight),
      title: cs('[data-testid="scene-title"]').fontFamily,
      ui: cs('[data-testid="binder-node-title"]').fontFamily,
      column: document.querySelector('[data-testid="editor-host"]')!.getBoundingClientRect().width,
      textW: getComputedStyle(document.documentElement).getPropertyValue('--text-w').trim(),
    };
  });
}

const first = (stack: string) => stack.split(',')[0].trim().replace(/^["']|["']$/g, '');

async function openDesk(page: Page) {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  return u;
}

test.describe('font (P1 #14; a dropdown since 2026-10-28)', () => {
  test('the local Cyrillic faces load for Russian text without relying on system fallback', async ({ page }) => {
    await openDesk(page);
    const loaded = await page.evaluate(async () => {
      const probe = 'Ёжик, съешь ещё этих мягких французских булок.';
      const families = ['Literata Variable', 'IBM Plex Sans', 'IBM Plex Mono'];
      return Promise.all(families.flatMap((family) => ['400', '600', 'italic 400', 'italic 600'].map(async (weight) => {
        const faces = await document.fonts.load(`${weight} 18px "${family}"`, probe);
        return faces.some((face) => face.status === 'loaded' && /U\+0?400-0?45F/i.test(face.unicodeRange));
      })));
    });
    expect(loaded).toEqual(Array(12).fill(true));
  });

  test('the button shows the chosen face; its list has the bundled faces first, each in its face, then the installed ones, monospace marked', async ({ page }) => {
    await openDesk(page);
    const u = await openWriting(page);
    await waitForIpc(page, 'fonts_list');
    await expect(u.fontButton).toHaveAttribute('data-font', 'literata');
    await expect(u.fontButton).toContainText('Literata (default)');
    await expect(u.fontOptions).toHaveCount(0);
    await openFontList(page);
    await expect(u.fontOptions).toHaveCount(BUNDLED.length + MOCK_SYSTEM_FONTS.length);
    const fonts = await u.fontOptions.evaluateAll((els) => els.map((e) => e.getAttribute('data-font')));
    expect(fonts).toEqual([...BUNDLED, ...MOCK_SYSTEM_FONTS.map((f) => `system:${f.family}`)]);
    await expect(u.fontOption('literata')).toHaveAttribute('aria-selected', 'true');
    const faces = await u.fontOptions.evaluateAll((els) =>
      els.map((e) => getComputedStyle(e.querySelector('.face') ?? e).fontFamily.split(',')[0].trim().replace(/^["']|["']$/g, '')),
    );
    expect(faces.slice(0, 4)).toEqual(['Literata Variable', 'IBM Plex Sans', 'IBM Plex Mono', 'Atkinson Hyperlegible']);
    expect(faces.slice(4)).toEqual(MOCK_SYSTEM_FONTS.map((f) => f.family));
    for (const f of MOCK_SYSTEM_FONTS) {
      const option = u.fontOption(`system:${f.family}`);
      if (f.monospace) await expect(option).toContainText('Monospace');
      else await expect(option).not.toContainText('Monospace');
    }
    await expect(u.fontOption('plex-mono')).toContainText('Typewriter');
    const heights = await u.fontOptions.evaluateAll((els) => [...new Set(els.map((e) => e.getBoundingClientRect().height))]);
    expect(heights).toEqual([32]);
  });

  test('fonts_list loads lazily: not at startup, once when Writing opens; Esc closes the list only; the search filters every face', async ({ page }) => {
    await openDesk(page);
    await page.waitForTimeout(300);
    expect(await ipcCalls(page, 'fonts_list')).toEqual([]);
    const u = await openWriting(page);
    await waitForIpc(page, 'fonts_list');
    await openFontList(page);
    await page.keyboard.press('Escape');
    await expect(u.fontPopup).toHaveCount(0);
    await expect(u.fontButton).toBeFocused();
    await expect(u.settingsSheet).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toHaveCount(0);
    await openWriting(page);
    expect(await ipcCalls(page, 'fonts_list')).toHaveLength(1);
    await openFontList(page);
    await page.keyboard.type('mono', { delay: 20 });
    await expect(u.fontOptions).toHaveCount(2);
    await expect(u.fontOption('plex-mono')).toBeVisible();
    await expect(u.fontOption('system:DejaVu Sans Mono')).toBeVisible();
    await expect(u.fontOption('system:DejaVu Serif')).toHaveCount(0);
    await page.keyboard.type('zzz');
    await expect(u.fontOptions).toHaveCount(0);
    await expect(page.getByTestId('settings-font-status')).toHaveText('No font matches.');
    await page.getByTestId('settings-writing').locator('h3').click();
    await expect(u.fontPopup).toHaveCount(0);
    await expect(u.fontButton).toHaveAttribute('data-font', 'literata');
  });

  test.describe('a saved system font', () => {
    test.use({ mockConfig: { settings: { editorFont: 'system:DejaVu Serif' } } });
    test('is listed at startup (to check it is installed) and shown', async ({ page }) => {
      await openDesk(page);
      await waitForIpc(page, 'fonts_list');
      expect(first((await faces(page)).prose)).toBe('DejaVu Serif');
    });
  });

  test('a choice applies live to .cm-content in every open scene, persists, and leaves the title and UI faces', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Cap Pos');
    await openScene(page, 'Platform at Dusk');
    const before = await faces(page);
    expect(first(before.prose)).toBe('Literata Variable');
    await openWriting(page);
    await waitForIpc(page, 'fonts_list');
    const mark = await ipcMark(page);
    for (const [font, family] of [
      ['plex-sans', 'IBM Plex Sans'],
      ['plex-mono', 'IBM Plex Mono'],
      ['atkinson', 'Atkinson Hyperlegible'],
      ['system:DejaVu Sans Mono', 'DejaVu Sans Mono'],
    ] as const) {
      await chooseFont(page, font);
      const now = await faces(page);
      expect(first(now.prose), font).toBe(family);
      expect(now.title).toBe(before.title);
      expect(now.ui).toBe(before.ui);
      await expect.poll(async () => (await mock.store(page)).editorFont).toBe(font);
    }
    expect(await appCalls(page, mark)).toEqual([]);
    await page.keyboard.press('Escape');
    await openScene(page, 'Cap Pos');
    expect(first((await faces(page)).prose)).toBe('DejaVu Sans Mono');
    await page.reload();
    await ui(page).recent('Kapal Lentera').click();
    await openScene(page, 'Cap Pos');
    expect(first((await faces(page)).prose)).toBe('DejaVu Sans Mono');
  });

  test('keys: ↓ on the button opens the list; ↓ moves without choosing; Enter chooses and closes', async ({ page }) => {
    await openDesk(page);
    const u = await openWriting(page);
    await waitForIpc(page, 'fonts_list');
    await u.fontButton.focus();
    await page.keyboard.press('ArrowDown');
    await expect(u.fontPopup).toBeVisible();
    await expect(u.fontSearch).toBeFocused();
    const activeFont = () => u.fontSearch.evaluate((el) => document.getElementById(el.getAttribute('aria-activedescendant') ?? '')?.dataset.font);
    expect(await activeFont()).toBe('literata');
    await page.keyboard.press('ArrowDown');
    expect(await activeFont()).toBe('plex-sans');
    expect(first((await faces(page)).prose)).toBe('Literata Variable');
    await page.keyboard.press('Enter');
    await expect(u.fontPopup).toHaveCount(0);
    await expect(u.fontButton).toBeFocused();
    await expect(u.fontButton).toHaveAttribute('data-font', 'plex-sans');
    expect(first((await faces(page)).prose)).toBe('IBM Plex Sans');
  });
});

test.describe('scrolling Settings past the font picker', () => {
  test.use({ mockConfig: { systemFonts: Array.from({ length: 200 }, (_, i) => ({ family: `Probe Face ${i + 1}`, monospace: i % 9 === 0 })) } });
  test('every wheel notch moves the sheet itself, down to the end and back up', async ({ page }) => {
    await openDesk(page);
    const u = await openSettings(page);
    await waitForIpc(page, 'fonts_list');
    await page.waitForTimeout(300);
    const panel = page.getByTestId('settings-page');
    const box = (await panel.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    const top = () => panel.evaluate((el) => Math.round(el.scrollTop));
    const max = () => panel.evaluate((el) => el.scrollHeight - el.clientHeight);
    expect(await max()).toBeGreaterThan(300);
    for (const dir of [1, -1]) {
      for (let i = 0; i < 100; i++) {
        const before = await top();
        const end = await max();
        if (dir > 0 ? before >= end - 1 : before <= 0) break;
        await page.mouse.wheel(0, 100 * dir);
        const want = dir > 0 ? Math.min(before + 100, Math.round(end)) : Math.max(before - 100, 0);
        await expect.poll(top, { message: `notch ${i} ${dir > 0 ? 'down' : 'up'} from ${before}` }).toBeGreaterThanOrEqual(want - 1);
        await expect.poll(top, { message: `notch ${i} ${dir > 0 ? 'down' : 'up'} from ${before}` }).toBeLessThanOrEqual(want + 1);
      }
      expect(await top()).toBe(dir > 0 ? Math.round(await max()) : 0);
    }
    await u.fontButton.scrollIntoViewIfNeeded();
    const at = await top();
    await u.fontButton.click();
    await expect(u.fontSearch).toBeFocused();
    expect(await top()).toBe(at);
    const list = (await page.getByTestId('settings-font-list').boundingBox())!;
    await page.mouse.move(list.x + list.width / 2, list.y + list.height / 2);
    for (let i = 0; i < 10; i++) await page.mouse.wheel(0, 100);
    await expect.poll(() => page.getByTestId('settings-font-list').evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
    expect(await top()).toBe(at);
  });
});

test.describe('size, spacing, width (P1 #15)', () => {
  test('ranges and steps; arrows apply live and persist; Reset puts back the defaults', async ({ page }) => {
    await openDesk(page);
    const u = await openWriting(page);
    const start = await faces(page);
    expect(start.size).toBe(18);
    expect(start.lineHeight).toBeCloseTo(18 * 1.66, 1);
    expect(start.textW).toBe('680px');
    for (const [loc, min, max, step, value] of [
      [u.textSize, '14', '26', '1', '18'],
      [u.lineSpacing, '1.3', '2.1', '0.02', '1.66'],
      [u.columnWidth, '520', '900', '10', '680'],
    ] as const) {
      await expect(loc).toHaveAttribute('type', 'range');
      expect(Number(await loc.getAttribute('min'))).toBe(Number(min));
      expect(Number(await loc.getAttribute('max'))).toBe(Number(max));
      expect(Number(await loc.getAttribute('step'))).toBe(Number(step));
      await expect(loc).toHaveValue(value);
    }
    const mark = await ipcMark(page);
    await u.textSize.focus();
    await page.keyboard.press('ArrowRight');
    await expect(u.textSize).toHaveValue('19');
    await expect(u.settingsWriting).toContainText('19 px');
    await u.lineSpacing.focus();
    await page.keyboard.press('ArrowRight');
    await expect(u.lineSpacing).toHaveValue('1.68');
    await u.columnWidth.focus();
    await page.keyboard.press('ArrowLeft');
    await expect(u.columnWidth).toHaveValue('670');
    const now = await faces(page);
    expect(now.size).toBe(19);
    expect(now.lineHeight).toBeCloseTo(19 * 1.68, 1);
    expect(now.textW).toBe('670px');
    await expect.poll(async () => (await mock.store(page)).editorSize).toBe(19);
    expect(await mock.store(page)).toMatchObject({ editorLeading: 1.68, editorWidth: 670 });
    expect(await appCalls(page, mark)).toEqual([]);
    await page.reload();
    await u.recent('Kapal Lentera').click();
    await openScene(page, 'Platform at Dusk');
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await page.waitForTimeout(500);
    const after = await faces(page);
    expect([after.size, after.textW]).toEqual([19, '670px']);
    expect(Math.abs(after.column - 670)).toBeLessThanOrEqual(1);
    await page.keyboard.press('Control+Backslash');
    await openWriting(page);
    await expect(u.textSize).toHaveValue('19');
    await chooseFont(page, 'plex-mono');
    await u.paragraphStyle('spaced').check();
    await u.typographyReset.click();
    await expect.poll(async () => {
      const s = await mock.store(page);
      return [s.editorFont, s.editorSize, s.editorLeading, s.editorWidth, s.paragraphStyle];
    }).toEqual(['literata', 18, 1.66, 680, 'book']);
    const reset = await faces(page);
    expect([first(reset.prose), reset.size, reset.textW]).toEqual(['Literata Variable', 18, '680px']);
    expect(reset.lineHeight).toBeCloseTo(18 * 1.66, 1);
    await expect(u.cmEditor).toHaveAttribute('data-paragraphs', 'book');
  });

  test.describe('the window caps the column', () => {
    test.use({ viewport: { width: 1280, height: 820 } });
    const textcol = (page: Page) => page.locator('[data-testid="write-view"] .textcol').evaluate((e) => Math.round(e.getBoundingClientRect().width));

    test('Contents open at 1280×820: the hint says what fits and to fold Contents; gone when the setting fits', async ({ page }) => {
      await openDesk(page);
      const w = await textcol(page);
      const u = await openWriting(page);
      const fits = page.getByTestId('settings-column-fits');
      expect(w).toBeLessThan(680);
      await expect(fits).toHaveText(`This window fits ${w} px. Fold Contents for more room.`);
      await u.columnWidth.focus();
      await page.keyboard.press('End');
      await expect(u.columnWidth).toHaveValue('900');
      await expect(fits).toHaveText(`This window fits ${w} px. Fold Contents for more room.`);
      await page.keyboard.press('Escape');
      await expect(u.settingsSheet).toBeHidden();
      await settled(page);
      expect(await textcol(page)).toBe(w);
      await openWriting(page);
      await u.columnWidth.focus();
      await page.keyboard.press('Home');
      await expect(u.columnWidth).toHaveValue('520');
      await expect(fits).toHaveCount(0);
    });

    test.describe('Contents folded', () => {
      test.use({ mockConfig: { settings: { editorWidth: 900, locale: 'id' } } });
      test('900 px: what fits, without the Contents advice (Indonesian)', async ({ page }) => {
        const u = await openDesk(page);
        await page.keyboard.press('Control+Backslash');
        await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
        await page.waitForTimeout(500);
        const w = await textcol(page);
        await openWriting(page);
        expect(w).toBeGreaterThan(680);
        expect(w).toBeLessThan(900);
        await expect(page.getByTestId('settings-column-fits')).toHaveText(`Jendela ini muat ${w} px.`);
      });
    });
  });

  test.describe('focus mode follows', () => {
    test.use({ mockConfig: { settings: { editorSize: 22, editorWidth: 760 } } });
    test('its prose is 2 px larger and its column 40 px narrower than the desk', async ({ page }) => {
      const u = await openDesk(page);
      const desk = await faces(page);
      expect(desk.size).toBe(22);
      expect(desk.textW).toBe('760px');
      await page.keyboard.press('Control+Period');
      await expect(u.app).toHaveAttribute('data-focus', 'true');
      await page.waitForTimeout(600);
      const focus = await faces(page);
      expect(focus.size).toBe(24);
      expect(Math.abs(focus.column - (760 - 40))).toBeLessThanOrEqual(1);
    });
  });

  test.describe('out-of-range or wrongly typed stored values', () => {
    test.use({ mockConfig: { settings: { editorSize: 40, editorLeading: '2', editorWidth: 100, editorFont: 'comic', paragraphStyle: 'wide' } } });
    test('are ignored: the defaults show', async ({ page }) => {
      const u = await openDesk(page);
      const f = await faces(page);
      expect([first(f.prose), f.size, f.textW]).toEqual(['Literata Variable', 18, '680px']);
      expect(f.lineHeight).toBeCloseTo(18 * 1.66, 1);
      await expect(u.cmEditor).toHaveAttribute('data-paragraphs', 'book');
    });
  });
});

test.describe('fallback (P1 #16)', () => {
  test.describe('a saved system font that is not installed', () => {
    test.use({ mockConfig: { settings: { editorFont: 'system:Nope Sans' } } });
    test('renders Literata, shows a quiet note, and keeps the setting', async ({ page }) => {
      await openDesk(page);
      await waitForIpc(page, 'fonts_list');
      await expect.poll(async () => first((await faces(page)).prose)).toBe('Literata Variable');
      const u = await openWriting(page);
      await expect(u.fontMissing).toBeVisible();
      await expect(u.fontMissing).toContainText('Nope Sans');
      expect((await mock.store(page)).editorFont).toBe('system:Nope Sans');
      await chooseFont(page, 'system:DejaVu Serif');
      await expect(u.fontMissing).toHaveCount(0);
      expect(first((await faces(page)).prose)).toBe('DejaVu Serif');
    });
  });

  test.describe('no installed fonts', () => {
    test.use({ mockConfig: { systemFonts: [] } });
    test('the bundled faces still work; the system list says so', async ({ page }) => {
      await openDesk(page);
      const u = await openWriting(page);
      await waitForIpc(page, 'fonts_list');
      await openFontList(page);
      await expect(u.fontOptions).toHaveCount(4);
      await expect(page.getByTestId('settings-font-status')).toContainText('No installed fonts');
      await u.fontOption('atkinson').click();
      expect(first((await faces(page)).prose)).toBe('Atkinson Hyperlegible');
    });
  });
});

test.describe('a11y (P1 #20)', () => {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(theme, () => {
      test.use({ colorScheme: theme });
      test('Settings with the Writing section has no axe violations', async ({ page }) => {
        await openDesk(page);
        await openWriting(page);
        await waitForIpc(page, 'fonts_list');
        await page.waitForTimeout(300);
        expect(await axe(page, '[data-testid="settings-sheet"]')).toEqual([]);
      });
    });
  }

  test('Tab reaches every Writing control', async ({ page }) => {
    await openDesk(page);
    const u = await openWriting(page);
    await waitForIpc(page, 'fonts_list');
    const want = {
      font: u.fontButton,
      size: u.textSize,
      spacing: u.lineSpacing,
      width: u.columnWidth,
      style: u.paragraphStyle('book'),
      reset: u.typographyReset,
    };
    const reached = new Set<string>();
    await page.getByTestId('settings-close').focus();
    for (let i = 0; i < 60 && reached.size < Object.keys(want).length; i++) {
      await page.keyboard.press('Tab');
      for (const [k, loc] of Object.entries(want)) if (await loc.evaluate((el) => el === document.activeElement).catch(() => false)) reached.add(k);
    }
    expect([...reached].sort()).toEqual(Object.keys(want).sort());
    expect(await callsSince(page, 'fonts_list')).toHaveLength(1);
  });
});

test.describe('formatting marks (M5a #3)', () => {
  test('the group says what each choice does (en), Tab reaches it, arrow keys switch it, and the choice persists', async ({ page }) => {
    await openDesk(page);
    const u = await openWriting(page);
    await expect(u.format.marks).toBeVisible();
    await expect(u.format.marks.locator('label:has(input[value="active-line"])')).toContainText("Show marks where I'm editing");
    await expect(u.format.marks.locator('label:has(input[value="never"])')).toContainText('Never show marks');
    await expect(u.format.marksRadio('never')).toBeChecked();
    await expect(u.format.marks.locator('input[type="radio"]').first()).toHaveAttribute('value', 'never');
    await u.paragraphStyle('book').focus();
    let reached = false;
    for (let i = 0; i < 40 && !reached; i++) {
      await page.keyboard.press('Tab');
      reached = await u.format.marks.evaluate((el) => el.contains(document.activeElement));
    }
    expect(reached, 'Tab reaches the formatting marks group').toBe(true);
    await expect(u.format.marksRadio('never')).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(u.format.marksRadio('active-line')).toBeChecked();
    await expect(u.format.editor).toHaveAttribute('data-marks', 'active-line');
    await page.keyboard.press('ArrowUp');
    await expect(u.format.marksRadio('never')).toBeChecked();
    await expect(u.format.editor).toHaveAttribute('data-marks', 'never');
    await page.keyboard.press('ArrowDown');
    await expect.poll(async () => (await mock.store(page)).formattingMarks).toBe('active-line');
    await page.reload();
    await u.recent('Kapal Lentera').click();
    await openScene(page, 'Platform at Dusk');
    await openWriting(page);
    await expect(u.format.marksRadio('active-line')).toBeChecked();
  });

  test.describe('in Indonesian', () => {
    test.use({ mockConfig: { settings: { locale: 'id' } } });
    test('the choices are worded in Indonesian', async ({ page }) => {
      await openDesk(page);
      const u = await openWriting(page);
      await expect(u.format.marks.locator('label:has(input[value="active-line"])')).toContainText('Tampilkan tanda di bagian yang sedang diedit');
      await expect(u.format.marks.locator('label:has(input[value="never"])')).toContainText('Sembunyikan tanda');
    });
  });
});

test.describe('editor undo and redo', () => {
  test('Ctrl+Shift+Z redoes in the main editor on Windows', async ({ page }) => {
    await page.addInitScript(() => {
      Object.defineProperty(navigator, 'platform', { get: () => 'Win32', configurable: true });
    });
    const u = await openDesk(page);
    await u.editor.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' WinRedoProbe');
    await expect(u.editor).toContainText('WinRedoProbe');

    await page.keyboard.press('Control+z');
    await expect(u.editor).not.toContainText('WinRedoProbe');

    await page.keyboard.press('Control+Shift+Z');
    await expect(u.editor).toContainText('WinRedoProbe');
  });
});
