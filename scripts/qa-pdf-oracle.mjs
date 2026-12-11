import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import * as pdfjsLib from 'pdfjs-dist/legacy/build/pdf.mjs';

const repoRoot = dirname(dirname(fileURLToPath(import.meta.url)));
const standardFontDataUrl = join(repoRoot, 'node_modules/pdfjs-dist/standard_fonts') + '/';

const args = process.argv.slice(2);
const selfTest = args.includes('--self-test');
const pos = args.filter((a) => !a.startsWith('--'));
const pdfPath = pos[0];
const expectedPagesArg = pos[1];
const expectedTexts = pos.slice(2);

if (!pdfPath) {
  console.error(
    'usage: node scripts/qa-pdf-oracle.mjs [--self-test] <file.pdf> [min-pages|=exact-pages] [expected-substring...]',
  );
  process.exit(2);
}

async function parsePdf(data) {
  const warnings = [];
  const origWarn = console.warn;
  console.warn = (...parts) => {
    warnings.push(parts.map(String).join(' '));
  };
  let loadingTask = null;
  try {
    loadingTask = pdfjsLib.getDocument({
      data,
      standardFontDataUrl,
      useSystemFonts: false,
      disableFontFace: true,
      verbosity: pdfjsLib.VerbosityLevel.WARNINGS,
    });
    const doc = await loadingTask.promise;
    const numPages = doc.numPages;
    let extracted = '';
    for (let p = 1; p <= numPages; p++) {
      const page = await doc.getPage(p);
      const tc = await page.getTextContent();
      extracted += tc.items.map((it) => ('str' in it ? it.str : '')).join(' ') + '\n';
    }
    return { numPages, extracted, warnings };
  } finally {
    if (loadingTask) {
      await loadingTask.destroy();
    }
    console.warn = origWarn;
  }
}

if (selfTest) {
  const raw = readFileSync(pdfPath);
  const corrupt = new Uint8Array(raw.subarray(0, Math.min(64, raw.length)));
  corrupt[0] = 0x58;
  let rejected = false;
  try {
    await parsePdf(corrupt);
  } catch {
    rejected = true;
  }
  if (!rejected) {
    throw new Error('qa-pdf-oracle --self-test failed to reject corrupted PDF');
  }
  console.log('ok   pdfjs-dist --self-test');
  process.exit(0);
}

const raw = new Uint8Array(readFileSync(pdfPath));
const { numPages, extracted, warnings } = await parsePdf(raw);

if (expectedPagesArg !== undefined) {
  const isExact = expectedPagesArg.startsWith('=');
  const rawNum = isExact ? expectedPagesArg.slice(1) : expectedPagesArg;
  const target = Number(rawNum);
  if (!Number.isInteger(target) || target < 1) {
    throw new Error(`${pdfPath}: invalid page expectation ${JSON.stringify(expectedPagesArg)}`);
  }
  if (isExact && numPages !== target) {
    throw new Error(`${pdfPath}: expected exact ${target} pages, got ${numPages}`);
  }
  if (!isExact && numPages < target) {
    throw new Error(`${pdfPath}: expected at least ${target} pages, got ${numPages}`);
  }
} else if (numPages < 1) {
  throw new Error(`${pdfPath}: PDF has 0 pages`);
}

for (const needle of expectedTexts) {
  if (!extracted.includes(needle)) {
    throw new Error(`${pdfPath}: expected extractable text not found: ${JSON.stringify(needle)}`);
  }
}
if (warnings.length > 0) {
  throw new Error(`${pdfPath}: pdfjs-dist emitted warnings: ${warnings.join(' | ')}`);
}
console.log(
  `ok   pdfjs-dist: ${pdfPath} (${numPages} pages, ${expectedTexts.length} text checks, 0 warnings)`,
);
