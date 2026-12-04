import { chromium } from 'playwright';
import { readFileSync } from 'node:fs';
const [dir, out] = process.argv.slice(2);
const master = (n) => 'data:image/svg+xml;base64,' + readFileSync(`${dir}/mark-${n}.svg`).toString('base64');
const pick = (s) => (s <= 16 ? 'tiny' : s <= 32 ? 'small' : 'large');
const sizes = [16, 24, 30, 32, 44, 48, 50, 64, 71, 89, 107, 128, 142, 150, 256, 284, 310, 512, 1024];
const b = await chromium.launch();
const p = await b.newPage({ deviceScaleFactor: 1 });
for (const s of sizes) {
  await p.setViewportSize({ width: s, height: s });
  await p.setContent(`<html><body style="margin:0;background:transparent"><img src="${master(pick(s))}" width="${s}" height="${s}" style="display:block"></body></html>`);
  await p.waitForFunction(() => document.images[0].complete);
  await p.screenshot({ path: `${out}/${s}.png`, omitBackground: true, clip: { x: 0, y: 0, width: s, height: s } });
}
await b.close();
console.log('rendered', sizes.length);
