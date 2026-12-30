import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';

export const STARTUP_LAST = {
  name: '0.2.0 Batch 5: Series Universe + Inline Furigana (all 4 views/modals/popovers + seriesData/WelcomeSeries lazy; furigana dialect/rubyWrap, series/furiganaPopover stores, bilingual EN/ID strings, redactSeries, 16 IPC wrappers)',
  bytes: 1_562_417,
} as const;
export const STARTUP_JUMP = 16_384;
export const PLAIN_STARTUP_BEFORE_M9B = 1_064_846;
export const AI_STARTUP_SLACK = 4_096;
export const AI_MARKERS = ['data-testid="ai-settings"', 'data-testid="ai-memory-sheet"', 'data-testid="ai-consent"', 'data-testid="ai-panel"', 'data-testid="ai-ask-answer"'] as const;
export const PDF_MARKERS = ['GlobalWorkerOptions', 'PDFDocumentProxy', 'pdfjs-dist'] as const;
export const RESEARCH_MARKER = 'data-testid="research-view"';
export const PLOT_MARKER = 'data-testid="plot-view"';
export const PLAN_MARKER = 'data-testid="plan-view"';
export const FAMILY_MARKER = 'data-testid="family-panel"';
export const NAMES_MARKER = 'data-testid="names-view"';
export const HISTORY_MARKER = 'data-testid="history-view">';
export const SYNC_PILL_MARKER = 'data-testid="sync-state"';
export const SYNC_PAGE_MARKER = 'data-testid="settings-sync"';
export const MOBILE_SHELL_MARKER = 'data-testid="mobile-spine"';
export const TIMELINE_MARKER = 'data-testid="timeline-view"';
export const STORYBOARD_MARKER = 'data-testid="storyboard-board"';
export const SKETCH_MARKER = 'data-testid="sketch-sheet"';
export const COMIC_MARGIN_MARKER = 'data-testid="comic-margin-panel"';
export const PUBLISH_SHEET_MARKER = 'data-testid="publish-sheet"';
export const PUBLISH_SETTINGS_MARKER = 'data-testid="settings-publish"';
export const PUBLISH_COMPILE_CARD_MARKER = 'data-testid="publish-compile-card"';
export const QUICK_SWITCHER_MARKER = 'data-testid="quick-switcher"';
export const QUOTE_CARD_MARKER = 'data-testid="quote-card-modal"';
export const SCENE_FIND_MARKER = 'data-testid="scene-find-bar"';
export const KEEP_BESIDE_MARKER = 'data-testid="keep-beside-pane"';
export const LENS_POPOVER_MARKER = 'data-testid="lens-popover"';
export const ONLINE_HISTORY_MARKER = 'data-testid="online-history-tab"';
export const DOCX_REVIEW_MARKER = 'data-testid="docx-review-sheet"';
export const WEB_COPY_MARKER = 'data-testid="web-copy-modal"';
export const BOOK_STUDIO_MARKER = 'data-testid="book-studio-modal"';
export const CHAPTER_FLOW_MARKER = 'data-testid="chapter-flow-view"';
export const CUTTINGS_DRAWER_MARKER = 'data-testid="cuttings-drawer"';
export const SPLIT_SCENE_MARKER = 'data-testid="split-scene-modal"';
export const MERGE_SCENES_MARKER = 'data-testid="merge-scenes-modal"';
export const READ_ALOUD_MARKER = 'data-testid="read-aloud-bar"';
export const SERIES_CODEX_MARKER = 'data-testid="series-codex-view"';
export const SERIES_TIMELINE_MARKER = 'data-testid="series-timeline"';
export const SERIES_MODAL_MARKER = 'data-testid="series-modal"';
export const FURIGANA_POPOVER_MARKER = 'data-testid="furigana-popover"';
export const LAZY_VIEWS = [
  ['Research view', RESEARCH_MARKER],
  ['Plot view', PLOT_MARKER],
  ['Plan view', PLAN_MARKER],
  ['family panel', FAMILY_MARKER],
  ['Names view', NAMES_MARKER],
  ['History view', HISTORY_MARKER],
  ['Sync pill', SYNC_PILL_MARKER],
  ['Sync page', SYNC_PAGE_MARKER],
  ['Mobile shell', MOBILE_SHELL_MARKER],
  ['Timeline view', TIMELINE_MARKER],
  ['Storyboard view', STORYBOARD_MARKER],
  ['Sketch sheet', SKETCH_MARKER],
  ['Comic margin panel', COMIC_MARGIN_MARKER],
  ['Publish sheet', PUBLISH_SHEET_MARKER],
  ['Publish settings', PUBLISH_SETTINGS_MARKER],
  ['Publish compile card', PUBLISH_COMPILE_CARD_MARKER],
  ['Quick switcher', QUICK_SWITCHER_MARKER],
  ['Quote card modal', QUOTE_CARD_MARKER],
  ['Scene find bar', SCENE_FIND_MARKER],
  ['Keep beside pane', KEEP_BESIDE_MARKER],
  ['Lens popover', LENS_POPOVER_MARKER],
  ['Online history tab', ONLINE_HISTORY_MARKER],
  ['DOCX review sheet', DOCX_REVIEW_MARKER],
  ['Web copy modal', WEB_COPY_MARKER],
  ['Book studio modal', BOOK_STUDIO_MARKER],
  ['Chapter flow view', CHAPTER_FLOW_MARKER],
  ['Cuttings drawer', CUTTINGS_DRAWER_MARKER],
  ['Split scene modal', SPLIT_SCENE_MARKER],
  ['Merge scenes modal', MERGE_SCENES_MARKER],
  ['Read aloud bar', READ_ALOUD_MARKER],
  ['Series codex view', SERIES_CODEX_MARKER],
  ['Series timeline tab', SERIES_TIMELINE_MARKER],
  ['Series modal', SERIES_MODAL_MARKER],
  ['Furigana popover', FURIGANA_POPOVER_MARKER],
] as const;

function walk(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)]));
}

export function entryOf(dist: string): string | null {
  try {
    const html = readFileSync(join(dist, 'index.html'), 'utf8');
    return /<script[^>]*\btype="module"[^>]*\bsrc="([^"]+)"/.exec(html)?.[1] ?? /<script[^>]*\bsrc="([^"]+)"[^>]*\btype="module"/.exec(html)?.[1] ?? null;
  } catch {
    return null;
  }
}

const inDist = (dist: string, url: string, from?: string): string => (url.startsWith('/') || !from ? resolve(dist, url.replace(/^\.?\//, '')) : resolve(dirname(from), url));

export function staticImports(code: string): string[] {
  const out = new Set<string>();
  for (const m of code.matchAll(/\bfrom\s*["']([^"']+\.m?js)["']/g)) out.add(m[1]);
  for (const m of code.matchAll(/\bimport\s*["']([^"']+\.m?js)["']/g)) out.add(m[1]);
  return [...out];
}

export function startupSet(dist: string): string[] {
  dist = resolve(dist);
  const src = entryOf(dist);
  if (!src) return [];
  const entry = inDist(dist, src);
  const seen = new Set<string>([entry]);
  const queue = [entry];
  try {
    const html = readFileSync(join(dist, 'index.html'), 'utf8');
    for (const m of html.matchAll(/<link[^>]*\brel="modulepreload"[^>]*\bhref="([^"]+)"/g)) {
      const f = inDist(dist, m[1]);
      if (!seen.has(f)) {
        seen.add(f);
        queue.push(f);
      }
    }
  } catch {
  }
  for (let i = 0; i < queue.length; i++) {
    let code: string;
    try {
      code = readFileSync(queue[i], 'utf8');
    } catch {
      continue;
    }
    for (const url of staticImports(code)) {
      const f = inDist(dist, url, queue[i]);
      if (!seen.has(f)) {
        seen.add(f);
        queue.push(f);
      }
    }
  }
  return [...seen];
}

export function checkDist(dist: string, max: number | null = null, last: number | null = STARTUP_LAST.bytes): string[] {
  dist = resolve(dist);
  const problems: string[] = [];
  try {
    readFileSync(join(dist, 'index.html'), 'utf8');
  } catch {
    return [`${dist}/index.html is missing: run the build first`];
  }
  const src = entryOf(dist);
  if (!src) return ['dist/index.html names no module script'];
  const entryPath = inDist(dist, src);
  try {
    readFileSync(entryPath, 'utf8');
  } catch {
    return [`the entry chunk ${src} is not in ${dist}`];
  }
  const files = walk(dist);
  const startup = startupSet(dist).filter((f) => files.includes(f));
  const startupSet_ = new Set(startup);
  const js = files.filter((f) => /\.m?js$/.test(f));
  const lazy = js.filter((f) => !startupSet_.has(f));
  const label = (f: string) => (f === entryPath ? `the entry chunk (${src})` : `the startup chunk ${relative(dist, f)} (imported by the entry chunk)`);
  const text = new Map(startup.map((f) => [f, readFileSync(f, 'utf8')]));

  for (const f of startup) {
    for (const m of PDF_MARKERS) if (text.get(f)!.includes(m)) problems.push(`${label(f)} contains "${m}": pdf.js is not lazy`);
  }
  if (!lazy.some((f) => readFileSync(f, 'utf8').includes('GlobalWorkerOptions'))) problems.push('no other chunk contains "GlobalWorkerOptions": pdf.js is not bundled as a chunk');
  if (!files.some((f) => /pdf\.worker.*\.m?js$/.test(f))) problems.push('no pdf.worker asset under dist/');
  for (const [name, marker] of LAZY_VIEWS) {
    const holders = startup.filter((f) => text.get(f)!.includes(marker));
    for (const f of holders) problems.push(`${label(f)} contains the ${name} (${marker}): it is not a chunk of its own`);
    if (!holders.length && !lazy.some((f) => readFileSync(f, 'utf8').includes(marker))) problems.push(`no chunk contains the ${name} (${marker})`);
  }
  const size = startup.reduce((n, f) => n + statSync(f).size, 0);
  if (max !== null && size > max) {
    const parts = startup.length > 1 ? `the entry chunk and ${startup.length - 1} chunk(s) it imports` : 'the entry chunk';
    problems.push(`the startup set (${parts}) is ${size.toLocaleString('en-US')} B, over ${max.toLocaleString('en-US')} B`);
  }
  if (last !== null && size - last > STARTUP_JUMP) {
    problems.push(`the startup set grew ${(size - last).toLocaleString('en-US')} B since ${STARTUP_LAST.name} (${last.toLocaleString('en-US')} B), more than ${STARTUP_JUMP.toLocaleString('en-US')} B in one change: find what got heavy, or explain it and move STARTUP_LAST`);
  }
  if (!files.some((f) => /(^|[\\/])standard_fonts[\\/]/.test(relative(dist, f)) && /(FoxitSans\.pfb|LiberationSans-Regular\.ttf)$/.test(f))) {
    problems.push("pdf.js's standard fonts (standard_fonts/FoxitSans.pfb or LiberationSans-Regular.ttf) are not under dist/");
  }
  return problems;
}

export function startupBytes(dist: string): number {
  return startupSet(dist).reduce((n, f) => n + (statSyncSafe(f) ?? 0), 0);
}
const statSyncSafe = (f: string): number | null => {
  try {
    return statSync(f).size;
  } catch {
    return null;
  }
};

export function aiCommandNames(file = 'src/lib/ipc/types/ai-commands.ts'): string[] {
  const src = readFileSync(file, 'utf8');
  const list = /AI_COMMANDS\s*=\s*\[([\s\S]*?)\]\s*as const/.exec(src)?.[1] ?? '';
  return [...list.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
}

const wholeWord = (text: string, name: string): boolean => new RegExp(`(?<![A-Za-z0-9_])${name}(?![A-Za-z0-9_])`).test(text);

export function checkAiDist(aiDist: string, plainDist: string, commands: string[] = aiCommandNames()): string[] {
  aiDist = resolve(aiDist);
  const plainSize = startupBytes(plainDist);
  if (plainSize === 0) return [`the plain dist (${plainDist}) has no startup set: build it first`];
  const problems = checkDist(aiDist, plainSize + AI_STARTUP_SLACK, null).map((p) => `${basenameOf(aiDist)}: ${p}`);
  const files = walk(aiDist).filter((f) => /\.m?js$/.test(f));
  const startup = new Set(startupSet(aiDist));
  for (const marker of AI_MARKERS) {
    const holders = files.filter((f) => readFileSync(f, 'utf8').includes(marker));
    if (!holders.length) problems.push(`${basenameOf(aiDist)}: no chunk contains ${marker}`);
    for (const f of holders.filter((h) => startup.has(h))) problems.push(`${basenameOf(aiDist)}: the startup chunk ${relative(aiDist, f)} contains ${marker}: the AI screens are not lazy`);
  }
  for (const f of startup) {
    let code: string;
    try {
      code = readFileSync(f, 'utf8');
    } catch {
      continue;
    }
    for (const name of commands) if (wholeWord(code, name)) problems.push(`${basenameOf(aiDist)}: the startup chunk ${relative(aiDist, f)} contains the AI command ${name}`);
  }
  if (!commands.length) problems.push('no AI command names read from src/lib/ipc/types/ai-commands.ts');
  return problems;
}
const basenameOf = (d: string) => d.split(/[\\/]/).filter(Boolean).pop() ?? d;

interface Fake {
  entry?: string;
  entryPad?: number;
  chunks?: Record<string, string>;
  extra?: Record<string, string>;
}

const LAZY: Record<string, string> = {
  'assets/pdf-abc123.js': 'export const w = pdfjs.GlobalWorkerOptions; // PDFDocumentProxy pdfjs-dist',
  'assets/Research-def456.js': `const t = '<main ${RESEARCH_MARKER}>';`,
  'assets/Plot-jkl012.js': `const t = '<main ${PLOT_MARKER}>';`,
  'assets/Plan-mno345.js': `const t = '<main ${PLAN_MARKER}>';`,
  'assets/FamilyPanel-pqr678.js': `const t = '<div ${FAMILY_MARKER}>';`,
  'assets/Names-stu901.js': `const t = '<section ${NAMES_MARKER}>';`,
  'assets/History-vwx234.js': `const t = '<section ${HISTORY_MARKER}>';`,
  'assets/SyncPill-yza567.js': `const t = '<button ${SYNC_PILL_MARKER}>';`,
  'assets/SyncSettings-bcd890.js': `const t = '<section ${SYNC_PAGE_MARKER}>';`,
  'assets/MobileShell-efg123.js': `const t = '<nav ${MOBILE_SHELL_MARKER}>';`,
  'assets/Timeline-hij456.js': `const t = '<main ${TIMELINE_MARKER}>';`,
  'assets/StoryboardBoard-klm789.js': `const t = '<div ${STORYBOARD_MARKER}>';`,
  'assets/SketchSheet-nop012.js': `const t = '<div ${SKETCH_MARKER}>';`,
  'assets/ComicMarginPanel-qrs345.js': `const t = '<div ${COMIC_MARGIN_MARKER}>';`,
  'assets/PublishSheet-tuv678.js': `const t = '<div ${PUBLISH_SHEET_MARKER}>';`,
  'assets/PublishSettings-wxy901.js': `const t = '<section ${PUBLISH_SETTINGS_MARKER}>';`,
  'assets/PublishCompileCard-zab234.js': `const t = '<section ${PUBLISH_COMPILE_CARD_MARKER}>';`,
  'assets/QuickSwitcher-cde567.js': `const t = '<div ${QUICK_SWITCHER_MARKER}>';`,
  'assets/QuoteCardModal-fgh890.js': `const t = '<div ${QUOTE_CARD_MARKER}>';`,
  'assets/SceneFindBar-ijk123.js': `const t = '<div ${SCENE_FIND_MARKER}>';`,
  'assets/KeepBesidePane-lmn456.js': `const t = '<aside ${KEEP_BESIDE_MARKER}>';`,
  'assets/LensPopover-opq789.js': `const t = '<div ${LENS_POPOVER_MARKER}>';`,
  'assets/OnlineHistoryTab-rst012.js': `const t = '<div ${ONLINE_HISTORY_MARKER}>';`,
  'assets/DocxReviewSheet-uvw345.js': `const t = '<div ${DOCX_REVIEW_MARKER}>';`,
  'assets/WebCopyModal-xyz678.js': `const t = '<div ${WEB_COPY_MARKER}>';`,
  'assets/BookStudioModal-abc901.js': `const t = '<div ${BOOK_STUDIO_MARKER}>';`,
  'assets/ChapterFlowView-def234.js': `const t = '<div ${CHAPTER_FLOW_MARKER}>';`,
  'assets/CuttingsDrawer-ghi567.js': `const t = '<aside ${CUTTINGS_DRAWER_MARKER}>';`,
  'assets/SplitSceneModal-jkl890.js': `const t = '<div ${SPLIT_SCENE_MARKER}>';`,
  'assets/MergeScenesModal-mno123.js': `const t = '<div ${MERGE_SCENES_MARKER}>';`,
  'assets/ReadAloudBar-pqr456.js': `const t = '<div ${READ_ALOUD_MARKER}>';`,
  'assets/SeriesCodexView-stu789.js': `const t = '<div ${SERIES_CODEX_MARKER}>';`,
  'assets/SeriesTimelineTab-vwx012.js': `const t = '<div ${SERIES_TIMELINE_MARKER}>';`,
  'assets/SeriesModal-yza345.js': `const t = '<div ${SERIES_MODAL_MARKER}>';`,
  'assets/FuriganaPopover-bcd678.js': `const t = '<div ${FURIGANA_POPOVER_MARKER}>';`,
};
const SHARED = 'assets/i18n-shared1.js';

const GOOD: Required<Fake> = {
  entry: `import{t as a}from"./i18n-shared1.js";import"./i18n-shared1.js";const lazy=[${Object.keys(LAZY)
    .map((f) => `()=>import("./${f.replace('assets/', '')}")`)
    .join(',')}];console.log("app",a);`,
  entryPad: 0,
  chunks: { ...LAZY, [SHARED]: 'export const t = (k) => k;' },
  extra: {
    'assets/pdf.worker.min-ghi789.mjs': 'self.onmessage = () => {};',
    'assets/standard_fonts/FoxitSans.pfb': 'font',
  },
};

const without = (...files: string[]) => Object.fromEntries(Object.entries(GOOD.chunks).filter(([f]) => !files.includes(f)));

function fakeDist(over: Fake & { drop?: string[] }): string {
  const dir = mkdtempSync(join(tmpdir(), 'kalem-bundle-'));
  const cfg = { ...GOOD, ...over };
  const files: Record<string, string> = {
    'index.html':
      '<!doctype html><html><head><script type="module" crossorigin src="/assets/index-xyz.js"></script><link rel="modulepreload" crossorigin href="/assets/i18n-shared1.js"></head><body></body></html>',
    'assets/index-xyz.js': cfg.entry + ' '.repeat(cfg.entryPad),
    ...cfg.chunks,
    ...cfg.extra,
  };
  for (const d of over.drop ?? []) delete files[d];
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
  return dir;
}

function selfTest(): number {
  let failed = 0;
  const expectOk = (name: string, over: Parameters<typeof fakeDist>[0], last: number | null = STARTUP_LAST.bytes) => {
    const dir = fakeDist(over);
    const p = checkDist(dir, null, last);
    rmSync(dir, { recursive: true, force: true });
    console.log(`${p.length === 0 ? 'ok  ' : 'FAIL'} ${name}${p.length ? `: ${p.join('; ')}` : ''}`);
    if (p.length) failed++;
  };
  const expectFound = (name: string, over: Parameters<typeof fakeDist>[0], re: RegExp) => {
    const dir = fakeDist(over);
    const p = checkDist(dir);
    rmSync(dir, { recursive: true, force: true });
    const hit = p.some((x) => re.test(x));
    console.log(`${hit ? 'ok  ' : 'FAIL'} ${name}${hit ? '' : `: not found in [${p.join('; ')}]`}`);
    if (!hit) failed++;
  };
  const staticTo = (f: string) => `import"./${f.replace('assets/', '')}";`;
  expectOk('a good bundle (entry + one shared startup chunk, every view lazy) passes', {});
  expectFound('pdf.js code in the entry chunk', { entry: 'import "pdfjs-dist"; new PDFDocumentProxy(); GlobalWorkerOptions' }, /entry chunk .*contains "(GlobalWorkerOptions|PDFDocumentProxy|pdfjs-dist)"/);
  expectFound('pdfjs-dist alone in the entry chunk', { entry: 'import("pdfjs-dist")' }, /contains "pdfjs-dist"/);
  expectFound('pdf.js code in the shared startup chunk', { chunks: { ...GOOD.chunks, [SHARED]: 'pdfjs.GlobalWorkerOptions' } }, /startup chunk .*i18n-shared1\.js.* contains "GlobalWorkerOptions"/);
  expectFound('no chunk holds pdf.js', { chunks: without('assets/pdf-abc123.js') }, /no other chunk contains "GlobalWorkerOptions"/);
  expectFound('no worker asset', { drop: ['assets/pdf.worker.min-ghi789.mjs'] }, /no pdf\.worker asset/);
  for (const [name, marker] of LAZY_VIEWS) {
    expectFound(`the ${name} inside the entry chunk`, { entry: `${GOOD.entry} x = '<main ${marker}>'` }, new RegExp(`entry chunk .*contains the ${name} .*not a chunk of its own`));
  }
  const lazyFile = (marker: string) => Object.keys(LAZY).find((f) => LAZY[f].includes(marker))!;
  for (const [name, marker] of LAZY_VIEWS) {
    expectFound(`no chunk holds the ${name}`, { chunks: without(lazyFile(marker)) }, new RegExp(`no chunk contains the ${name}`));
  }
  const planFile = lazyFile(PLAN_MARKER);
  const familyFile = lazyFile(FAMILY_MARKER);
  expectFound('the entry statically importing the chunk with the Plan view', { entry: GOOD.entry + staticTo(planFile) }, /startup chunk .*Plan-mno345\.js.* contains the Plan view/);
  expectFound('the entry statically importing the chunk with the family panel', { entry: GOOD.entry + staticTo(familyFile) }, /startup chunk .*FamilyPanel-pqr678\.js.* contains the family panel/);
  expectFound('a chunk reached through the shared chunk (transitive) with the Names view', { chunks: { ...GOOD.chunks, [SHARED]: `export const t = (k) => k;${staticTo(lazyFile(NAMES_MARKER))}` } }, /contains the Names view/);
  expectOk('no ceiling: a 2 MB startup set 1 KB past the last accepted size passes', { entryPad: 2_000_000 }, 1_999_000);
  const half = Math.ceil((STARTUP_LAST.bytes + STARTUP_JUMP) / 2) + 1;
  expectFound('a startup set split over two chunks that together grew past STARTUP_JUMP', { entryPad: half, chunks: { ...GOOD.chunks, [SHARED]: 'x'.repeat(half) } }, /grew [\d,]+ B since/);
  expectOk('chunks that only a dynamic import reaches may hold the markers and be big', { chunks: { ...GOOD.chunks, 'assets/Plot-jkl012.js': `const t = '<main ${PLOT_MARKER}>';${' '.repeat(3_000_000)}` } });
  expectFound('no standard fonts', { drop: ['assets/standard_fonts/FoxitSans.pfb'] }, /standard fonts/);
  expectOk('the LiberationSans font alone is enough', { drop: ['assets/standard_fonts/FoxitSans.pfb'], extra: { ...GOOD.extra, 'assets/standard_fonts/LiberationSans-Regular.ttf': 'font' } });
  expectFound('a missing index.html', { drop: ['index.html'] }, /index\.html is missing/);
  expectFound('a startup set that grew more than STARTUP_JUMP in one change', { entryPad: STARTUP_LAST.bytes + STARTUP_JUMP + 1 - GOOD.entry.length - GOOD.chunks[SHARED].length }, /grew [\d,]+ B since/);
  expectOk('a startup set that grew exactly STARTUP_JUMP passes', { entryPad: STARTUP_LAST.bytes + STARTUP_JUMP - GOOD.entry.length - GOOD.chunks[SHARED].length });

  const CMDS = ['ai_overview', 'ai_key_set'];
  const AI_LAZY: Record<string, string> = {
    'assets/AiSettings-a1.js': `const t = '<section ${AI_MARKERS[0]}>';`,
    'assets/AiMemorySheet-b2.js': `const t = '<div ${AI_MARKERS[1]}>';`,
    'assets/AiConsent-c3.js': `const t = '<div ${AI_MARKERS[2]}>';`,
    'assets/AiPanel-e5.js': `const t = '<section ${AI_MARKERS[3]} role="region">'; const a = '<div ${AI_MARKERS[4]}>';`,
    'assets/hooks-f6.js': 'export const go = () => import("./AiPanel-e5.js");',
    'assets/aiIpc-d4.js': 'export const o = () => call("ai_overview"); export const k = () => call("ai_key_set");',
  };
  const aiEntry = (extra = '') => GOOD.entry.replace('console.log', `${extra}console.log`);
  const checkAi = (over: Parameters<typeof fakeDist>[0]) => {
    const plain = fakeDist({});
    const aiDir = fakeDist({ ...over, chunks: { ...GOOD.chunks, ...AI_LAZY, ...(over.chunks ?? {}) } });
    const p = checkAiDist(aiDir, plain, CMDS);
    rmSync(plain, { recursive: true, force: true });
    rmSync(aiDir, { recursive: true, force: true });
    return p;
  };
  const aiOk = (name: string, over: Parameters<typeof fakeDist>[0]) => {
    const p = checkAi(over);
    console.log(`${p.length === 0 ? 'ok  ' : 'FAIL'} ${name}${p.length ? `: ${p.join('; ')}` : ''}`);
    if (p.length) failed++;
  };
  const aiFound = (name: string, over: Parameters<typeof fakeDist>[0], re: RegExp) => {
    const p = checkAi(over);
    const hit = p.some((x) => re.test(x));
    console.log(`${hit ? 'ok  ' : 'FAIL'} ${name}${hit ? '' : `: not found in [${p.join('; ')}]`}`);
    if (!hit) failed++;
  };
  aiOk('M9a: a good AI dist (AI screens and commands in lazy chunks, startup within +4,096 B) passes', { entry: aiEntry() });
  aiOk('M9a: an AI startup set exactly plain + 4,096 B passes', { entry: aiEntry(), entryPad: AI_STARTUP_SLACK - (aiEntry().length - GOOD.entry.length) });
  aiFound('M9a: an AI startup set 1 B over plain + 4,096', { entry: aiEntry(), entryPad: AI_STARTUP_SLACK - (aiEntry().length - GOOD.entry.length) + 1 }, /startup set .* over/);
  aiFound('M9a: the entry statically importing the AI settings chunk', { entry: aiEntry(`import"./AiSettings-a1.js";`) }, /startup chunk .*AiSettings-a1\.js.* contains data-testid="ai-settings"/);
  aiFound('M9a: the shared startup chunk statically importing the memory sheet (transitive)', { chunks: { ...GOOD.chunks, [SHARED]: 'export const t = (k) => k;import"./AiMemorySheet-b2.js";' } }, /startup chunk .*AiMemorySheet-b2\.js.* contains data-testid="ai-memory-sheet"/);
  aiFound('M9a: no chunk holds the consent sheet', { chunks: { ...GOOD.chunks, 'assets/AiConsent-c3.js': 'x' } }, /no chunk contains data-testid="ai-consent"/);
  aiFound('M9a: an AI command name in the entry chunk', { entry: aiEntry('call("ai_key_set");') }, /startup chunk .*contains the AI command ai_key_set/);
  aiOk('M9a: a longer identifier that merely holds an AI command name is no match (xai_overviewx)', { entry: aiEntry('const xai_overviewx = 1;') });
  aiFound('M9b: the hooks chunk (in the startup set) statically importing AiPanel', { entry: aiEntry(`import"./hooks-f6.js";`), chunks: { 'assets/hooks-f6.js': 'import"./AiPanel-e5.js";export const go = 1;' } }, /startup chunk .*AiPanel-e5\.js.* contains data-testid="ai-panel"/);
  aiOk('M9b: the hooks chunk in the startup set with a dynamic import of AiPanel passes', { entry: aiEntry(`import"./hooks-f6.js";`) });
  aiFound('M9b: no chunk holds the task panel', { chunks: { 'assets/AiPanel-e5.js': `const a = '<div ${AI_MARKERS[4]}>';` } }, /no chunk contains data-testid="ai-panel"/);
  aiFound('M9b: no chunk holds the Ask answer', { chunks: { 'assets/AiPanel-e5.js': `const t = '<section ${AI_MARKERS[3]}>';` } }, /no chunk contains data-testid="ai-ask-answer"/);
  aiFound('M9a: the plain rules still apply to dist-ai (the Plan view in its entry chunk)', { entry: aiEntry(`x = '<main ${PLAN_MARKER}>'`) }, /entry chunk .*contains the Plan view/);
  console.log(failed ? `self-test: ${failed} FAILED` : 'self-test: ok');
  return failed ? 1 : 0;
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  if (args.includes('--self-test')) process.exit(selfTest());
  const aiAt = args.indexOf('--ai');
  const aiDist = aiAt >= 0 ? args[aiAt + 1] : null;
  if (aiAt >= 0 && (!aiDist || aiDist.startsWith('--'))) {
    console.error('usage: bun scripts/check-bundle.ts [dist] [--ai <dist-ai>]');
    process.exit(2);
  }
  const dist = args.find((a, i) => !a.startsWith('--') && (aiAt < 0 || i !== aiAt + 1)) ?? 'dist';
  const problems = [...checkDist(dist), ...(aiDist ? checkAiDist(aiDist, dist) : [])];
  if (problems.length) {
    for (const p of problems) console.error(`bundle: ${p}`);
    process.exit(1);
  }
  if (aiDist) console.log(`bundle ok (AI): the startup set of ${aiDist} is ${startupBytes(aiDist).toLocaleString('en-US')} B (plain ${startupBytes(dist).toLocaleString('en-US')} B + at most ${AI_STARTUP_SLACK.toLocaleString('en-US')}); the AI screens and commands are in chunks outside it`);
  const set = startupSet(dist);
  const size = set.reduce((n, f) => n + statSync(f).size, 0);
  const delta = size - STARTUP_LAST.bytes;
  console.log(`bundle ok: the startup set (${set.length} chunk(s): ${set.map((f) => relative(dist, f)).join(', ')}) is ${size.toLocaleString('en-US')} B (${delta >= 0 ? '+' : ''}${delta.toLocaleString('en-US')} B since ${STARTUP_LAST.name}, at most +${STARTUP_JUMP.toLocaleString('en-US')}); pdf.js, its worker, its fonts and the Research, Plot, Plan, Names and History views and the family panel are separate`);
}
