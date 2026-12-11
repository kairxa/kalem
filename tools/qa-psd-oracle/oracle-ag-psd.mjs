import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const jsCacheDir = process.env.KALEM_PSD_ORACLE_JS_DIR;
if (!jsCacheDir) {
  console.error('KALEM_PSD_ORACLE_JS_DIR is required');
  process.exit(2);
}

const agPsdMod = await import(pathToFileURL(join(jsCacheDir, 'node_modules/ag-psd/dist/index.js')).href);
const { initializeCanvas, readPsd } = agPsdMod;

initializeCanvas(
  () => {
    throw new Error('unexpected canvas creation when useImageData: true');
  },
  (w, h) => ({ width: w, height: h, data: new Uint8ClampedArray(w * h * 4) }),
);

function assert(cond, msg) {
  if (!cond) {
    throw new Error(`ag-psd oracle failure: ${msg}`);
  }
}

function runSelfTest(samplePath) {
  const original = readFileSync(samplePath);
  const badSig = Buffer.from(original);
  badSig[0] = 0x58;
  let rejectedSig = false;
  try {
    readPsd(badSig, { skipLayerImageData: false, useImageData: true });
  } catch {
    rejectedSig = true;
  }
  assert(rejectedSig, 'self-test failed to reject corrupted 8BPS header');

  const truncated = original.subarray(0, 128);
  let rejectedTrunc = false;
  try {
    readPsd(truncated, { skipLayerImageData: false, useImageData: true });
  } catch {
    rejectedTrunc = true;
  }
  assert(rejectedTrunc, 'self-test failed to reject truncated PSD');
  console.log('ok   ag-psd --self-test');
}

const args = process.argv.slice(2);
const selfTest = args.includes('--self-test');
const dir = args.find((a) => !a.startsWith('--'));
if (!dir) {
  console.error('usage: node oracle-ag-psd.mjs [--self-test] <fixtures-dir>');
  process.exit(2);
}

const manifest = JSON.parse(readFileSync(join(dir, 'manifest.json'), 'utf8'));
if (selfTest) {
  runSelfTest(join(dir, manifest.fixtures[0].file));
  process.exit(0);
}

for (const fx of manifest.fixtures) {
  const buf = readFileSync(join(dir, fx.file));
  const psd = readPsd(buf, { skipLayerImageData: false, useImageData: true });

  assert(psd.width === fx.width, `${fx.file}: width ${psd.width} !== ${fx.width}`);
  assert(psd.height === fx.height, `${fx.file}: height ${psd.height} !== ${fx.height}`);
  assert(psd.bitsPerChannel === 8, `${fx.file}: bitsPerChannel ${psd.bitsPerChannel} !== 8`);
  assert(psd.channels === (fx.transparent ? 4 : 3), `${fx.file}: channels ${psd.channels}`);

  const res = psd.imageResources?.resolutionInfo;
  assert(res !== undefined, `${fx.file}: missing resolutionInfo`);
  assert(
    Math.abs(res.horizontalResolution - fx.dpi) < 0.01 &&
      Math.abs(res.verticalResolution - fx.dpi) < 0.01,
    `${fx.file}: DPI ${res.horizontalResolution}x${res.verticalResolution} !== ${fx.dpi}`,
  );

  const guides = psd.imageResources?.gridAndGuidesInformation?.guides ?? [];
  assert(guides.length === fx.guide_count, `${fx.file}: guides ${guides.length} !== ${fx.guide_count}`);
  for (const g of guides) {
    const limit = g.direction === 'vertical' ? fx.width : fx.height;
    assert(g.location > 0 && g.location < limit, `${fx.file}: guide ${g.location} out of [0, ${limit}]`);
  }

  const layers = psd.children ?? [];
  assert(layers.length === fx.layers.length, `${fx.file}: layer count ${layers.length} !== ${fx.layers.length}`);
  for (let i = 0; i < fx.layers.length; i++) {
    const got = layers[i];
    const want = fx.layers[i];
    assert(got.name === want.name, `${fx.file}: layer[${i}] name ${got.name} !== ${want.name}`);
    assert(
      (got.blendMode ?? 'normal') === want.blend,
      `${fx.file}: layer ${want.name} blend ${got.blendMode} !== ${want.blend}`,
    );
    const gotOpacityU8 = Math.round((got.opacity ?? 1) * 255);
    assert(
      Math.abs(gotOpacityU8 - want.opacity) <= 1,
      `${fx.file}: layer ${want.name} opacity ${gotOpacityU8} !== ${want.opacity}`,
    );
    assert(
      Boolean(!got.hidden) === want.visible,
      `${fx.file}: layer ${want.name} visible ${!got.hidden} !== ${want.visible}`,
    );
    if (want.empty_bbox) {
      assert(
        (got.top ?? 0) === 0 &&
          (got.left ?? 0) === 0 &&
          (got.bottom ?? 0) === 0 &&
          (got.right ?? 0) === 0,
        `${fx.file}: layer ${want.name} expected empty bbox [0,0,0,0]`,
      );
    } else {
      assert(
        got.imageData !== undefined && got.imageData.width > 0 && got.imageData.height > 0,
        `${fx.file}: layer ${want.name} missing non-empty imageData`,
      );
    }
  }

  assert(
    psd.imageData !== undefined && psd.imageData.width === fx.width && psd.imageData.height === fx.height,
    `${fx.file}: merged composite imageData dimensions mismatch`,
  );
  console.log(`ok   ag-psd: ${fx.file} (${fx.width}x${fx.height} @ ${fx.dpi}dpi, ${layers.length} layers, ${guides.length} guides)`);
}
