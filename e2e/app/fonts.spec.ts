import { expect, test } from '../fixtures';
import { openSample, openScene } from '../helpers/ui';

test('Literata Variable and IBM Plex Sans are loaded from the app origin', async ({ page, baseURL }) => {
  const fontUrls: string[] = [];
  const foreign: string[] = [];
  page.on('request', (req) => {
    if (req.resourceType() === 'font') fontUrls.push(req.url());
    if (!req.url().startsWith(baseURL!) && !req.url().startsWith('data:')) foreign.push(req.url());
  });
  await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await page.evaluate(() => document.fonts.ready);

  const fonts = await page.evaluate(async () => {
    await document.fonts.load('18px "Literata Variable"');
    await document.fonts.load('14px "IBM Plex Sans"');
    const faces = [...document.fonts].map((f) => ({ family: f.family.replace(/"/g, ''), status: f.status, style: f.style, weight: f.weight }));
    return {
      literata: document.fonts.check('18px "Literata Variable"'),
      plex: document.fonts.check('14px "IBM Plex Sans"'),
      loaded: faces.filter((f) => f.status === 'loaded').map((f) => f.family),
      prose: getComputedStyle(document.querySelector('.cm-content')!).fontFamily,
      ui: getComputedStyle(document.body).fontFamily,
    };
  });
  expect(fonts.literata).toBe(true);
  expect(fonts.plex).toBe(true);
  expect(fonts.loaded).toContain('Literata Variable');
  expect(fonts.loaded).toContain('IBM Plex Sans');
  expect(fonts.prose).toMatch(/^"?Literata Variable"?,/);
  expect(fonts.ui).toMatch(/^"?IBM Plex Sans"?,/);

  expect(fontUrls.length).toBeGreaterThan(0);
  for (const url of fontUrls) expect(url.startsWith(baseURL!), url).toBe(true);
  expect(foreign).toEqual([]);
  expect(fontUrls.filter((u) => /cyrillic|greek|vietnamese/.test(u))).toEqual([]);
});

for (const [font, family] of [
  ['plex-mono', 'IBM Plex Mono'],
  ['atkinson', 'Atkinson Hyperlegible'],
] as const) {
  test.describe(`Writing font ${family}`, () => {
    test.use({ mockConfig: { settings: { editorFont: font } } });

    test(`${family} loads from the app origin when chosen (regular, italic, bold)`, async ({ page, baseURL }) => {
      const fontUrls: string[] = [];
      const foreign: string[] = [];
      page.on('request', (req) => {
        if (req.resourceType() === 'font') fontUrls.push(req.url());
        if (!req.url().startsWith(baseURL!) && !req.url().startsWith('data:')) foreign.push(req.url());
      });
      await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await page.evaluate(() => document.fonts.ready);
      const r = await page.evaluate(async (fam) => {
        for (const spec of [`18px "${fam}"`, `italic 18px "${fam}"`, `bold 18px "${fam}"`, `italic bold 18px "${fam}"`]) await document.fonts.load(spec);
        const faces = [...document.fonts].filter((f) => f.family.replace(/"/g, '') === fam);
        return {
          check: document.fonts.check(`18px "${fam}"`),
          loaded: faces.filter((f) => f.status === 'loaded').map((f) => `${f.style} ${f.weight}`),
          prose: getComputedStyle(document.querySelector('.cm-content')!).fontFamily,
        };
      }, family);
      expect(r.check).toBe(true);
      expect(r.prose.split(',')[0].replace(/"/g, '').trim()).toBe(family);
      expect(r.loaded.some((f) => f.startsWith('normal'))).toBe(true);
      expect(r.loaded.some((f) => f.startsWith('italic'))).toBe(true);
      expect(r.loaded.some((f) => !/ 400$/.test(f))).toBe(true);
      const own = fontUrls.filter((u) => u.toLowerCase().includes(font === 'plex-mono' ? 'ibm-plex-mono' : 'atkinson'));
      expect(own.length).toBeGreaterThan(0);
      for (const url of fontUrls) expect(url.startsWith(baseURL!), url).toBe(true);
      expect(foreign).toEqual([]);
      expect(fontUrls.filter((u) => /cyrillic|greek|vietnamese/.test(u))).toEqual([]);
    });
  });
}
