import { chromium } from 'playwright-core';
import { execFileSync, spawn } from 'node:child_process';
import { appendFile, mkdir, readFile, readdir, rm, stat, writeFile } from 'node:fs/promises';
import { release, tmpdir } from 'node:os';
import { basename, dirname, join, relative, resolve, sep } from 'node:path';
import { createHash, randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { deflateSync, inflateRawSync, inflateSync } from 'node:zlib';

import { TREND_HEADER, parseProcessStart, startupBudget, startupVerdict, trendLine } from './startup.js';

const PORT = Number(process.env.KALEM_CDP_PORT ?? 9222);
const OUT = resolve(process.env.KALEM_SMOKE_OUT ?? 'out');
const argv = new Set(process.argv.slice(2));
const FLAVOUR = argv.has('--flavour=ai') ? 'ai' : 'plain';
const TYPED = 'Halo dari smoke test. Hello from the smoke test.';

const UI = {
  bubble: '[data-testid="format-bubble"]',
  bubbleComment: '[data-testid="format-comment"]',
  commentNote: '[data-testid="comment-note"]',
  commentText: '[data-testid="comment-text"]',
  commentLeader: '[data-testid="comment-leader"]',
  footnoteNote: '[data-testid="footnote-note"]',
  footnoteText: '[data-testid="footnote-text"]',
  footnoteLeader: '[data-testid="footnote-leader"]',
  recentItem: '[data-testid="recent-item"]',
  tree: '[data-testid="binder-tree"]',
  newScene: '[data-testid="new-scene"]',
  editor: '[data-testid="editor-host"] .cm-content',
  row: (base) => `[data-testid="binder-node"][title$="/${base}"]`,
  rowMenu: '[data-testid="binder-node-menu"]',
  menuTrash: '[data-testid="binder-menu-trash"]',
  menuStatus: '[data-testid="binder-menu-status"]',
  menuStatusDraft: '[data-testid="binder-menu-status-draft"]',
  restore: '[data-testid="binder-restore"]',
  app: '[data-testid="app"]',
  line: '[data-testid="editor-host"] .cm-line',
  windowMin: '[data-testid="window-min"]',
  windowMax: '[data-testid="window-max"]',
  windowClose: '[data-testid="window-close"]',
  saveState: '[data-testid="save-state"]',
  corkboard: '[data-testid="corkboard"]',
  card: '[data-testid="card"]',
  cardTitle: '[data-testid="card-title"]',
  cardSynopsis: '[data-testid="card-synopsis"]',
  cardSynopsisInput: '[data-testid="card-synopsis-input"]',
  boardUp: '[data-testid="board-up"]',
  spineCollections: '[data-testid="contents-jump-collections"]',
  collectionRow: '[data-testid="collection-row"]',
  collectionNewSmart: '[data-testid="collection-new-smart"]',
  editor_: '[data-testid="collection-editor"]',
  ceName: '[data-testid="collection-editor-name"]',
  ceStatusDraft: '[data-testid="collection-editor-status"] input[value="draft"]',
  ceCount: '[data-testid="collection-editor-count"]',
  ceSave: '[data-testid="collection-editor-save"]',
  historyView: '[data-testid="history-view"]',
  versionRow: '[data-testid="version-row"]',
  compareView: '[data-testid="compare-view"]',
  restoreVersion: '[data-testid="restore-version"]',
  restoreConfirm: '[data-testid="restore-confirm"]',
  snapshotSheet: '[data-testid="snapshot-sheet"]',
  snapshotTitle: '[data-testid="snapshot-title"]',
  searchPanel: '[data-testid="search-panel"]',
  searchInput: '[data-testid="search-input"]',
  searchReplace: '[data-testid="search-replace"]',
  searchSummary: '[data-testid="search-summary"]',
  searchReplaceAll: '[data-testid="search-replace-all"]',
  searchReplaceConfirm: '[data-testid="search-replace-confirm"]',
  searchClose: '[data-testid="search-close"]',
  spineConflictsBadge: '[data-testid="spine-conflicts-badge"]',
  historyTabConflicts: '[data-testid="history-tab-conflicts"]',
  conflictRow: '[data-testid="conflict-row"]',
  conflictView: '[data-testid="conflict-view"]',
  conflictTakeTheirs: '[data-testid="conflict-take-theirs"]',
  conflictTakeTheirsConfirm: '[data-testid="conflict-take-theirs-confirm"]',
  settingsWriting: '[data-testid="settings-writing"]',
  fontOption: '[data-testid="settings-font-option"]',
  fontSearch: '[data-testid="settings-font-search"]',
  fontButton: '[data-testid="settings-font-button"]',
  fontPopup: '[data-testid="settings-font-popup"]',
  typographyReset: '[data-testid="settings-typography-reset"]',
  detailsToggle: '[data-testid="margin-details-toggle"]',
  dateField: (key) => `[data-testid="inspector-field"][data-key="${key}"] [data-testid="inspector-input"]`,
  mark: '[data-testid="editor-host"] .cm-codex-mention',
  codexCreate: '[data-testid="codex-create"]',
  codexCreateName: '[data-testid="codex-create-name"]',
  codexRow: '[data-testid="codex-row"]',
  namesOpen: '[data-testid="names-open"]',
  namesView: '[data-testid="names-view"]',
  nameRow: '[data-testid="name-row"]',
  nameStar: '[data-testid="name-star"]',
  shortlistRow: '[data-testid="shortlist-row"]',
  marksNever: '[data-testid="settings-formatting-marks"] input[value="never"]',
  marksActive: '[data-testid="settings-formatting-marks"] input[value="active-line"]',
  menuCompile: '[data-testid="binder-menu-compile"]',
  compileOpen: '[data-testid="compile-open"]',
  compileSheet: '[data-testid="compile-sheet"]',
  image: '[data-testid="editor-image"]',
  imageImg: '[data-testid="editor-image-img"]',
  captionInput: '[data-testid="editor-image-caption-input"]',
  trashEmpty: '[data-testid="trash-empty"]',
  confirmSheet: '[data-testid="confirm-sheet"]',
  confirmOk: '[data-testid="confirm-ok"]',
  settingsSheet: '[data-testid="settings-sheet"]',
  settingsTheme: '[data-testid="settings-theme"]',
  themeFollow: '[data-testid="theme-follow"]',
  themeCard: (id) => `[data-testid="theme-card"][data-theme-id="${id}"]`,
  titlebar: '[data-testid="titlebar"]',
  revisionPill: '[data-testid="revision-pill"]',
  revisionStart: '[data-testid="revision-start"]',
  revisionEnd: '[data-testid="revision-end"]',
  revMark: (n) => `[data-testid="editor-host"] .cm-content .cm-rev[data-round="${n}"]`,
  researchSection: '[data-testid="research-section"]',
  researchAdd: '[data-testid="research-add"]',
  researchAddClip: '[data-testid="research-add-clip"]',
  researchRow: '[data-testid="research-row"]',
  researchView: '[data-testid="research-view"]',
  researchImage: '[data-testid="research-image"]',
  researchPdfPage: '[data-testid="research-pdf-page"]',
  researchKicker: '[data-testid="research-kicker"]',
  clipSheet: '[data-testid="clip-sheet"]',
  clipUrl: '[data-testid="clip-url"]',
  clipError: '[data-testid="clip-error"]',
  clipFallback: '[data-testid="clip-fallback"]',
  clipText: '[data-testid="clip-text"]',
  clipSaveText: '[data-testid="clip-save-text"]',
  plotEmpty: '[data-testid="plot-empty"]',
  plotGrid: '[data-testid="plot-grid"]',
  plotAddPlotline: '[data-testid="plot-add-plotline"]',
  plotAddColumn: '[data-testid="plot-add-column"]',
  plotCell: (plotline) => `[data-testid="plot-cell"][data-plotline="${plotline}"]`,
  plotCellInput: '[data-testid="plot-cell-input"]',
  plotCard: (id) => `[data-testid="plot-card"][data-id="${id}"]`,
  plotStructure: '[data-testid="plot-structure"]',
  beatChip: '[data-testid="beat-chip"]',
  plotEmptyPlan: '[data-testid="plot-empty-plan"]',
  plotPlan: '[data-testid="plot-plan"]',
  planView: '[data-testid="plan-view"]',
  planLogline: '[data-testid="plan-logline"]',
  planStep: (n) => `[data-testid="plan-step"][data-step="${n}"]`,
  planFolderAdd: '[data-testid="plan-folder-add"]',
  planFolderSynopsis: '[data-testid="plan-folder-synopsis"]',
  nameFamily: '[data-testid="name-family"]',
  familyPanel: '[data-testid="family-panel"]',
  familyAdd: (role) => `[data-testid="family-add"][data-role="${role}"]`,
  familySlot: (role) => `[data-testid="family-slot"][data-role="${role}"]`,
  familyCandidate: '[data-testid="family-candidate"]',
  familyChoose: '[data-testid="family-candidate-choose"]',
  familyCreateAll: '[data-testid="family-create-all"]',
  namesCulture: '[data-testid="names-culture"]',
  codexNew: '[data-testid="codex-new"]',
  codexNewKindLore: '[data-testid="codex-new-kind"][data-kind="lore"]',
  entryLink: '[data-testid="entry-link"]',
  loreMark: '[data-testid="editor-host"] .cm-codex-mention[data-kind="lore"]',
};
const STATS_HEADER = 'ts,doc_id,delta_chars,delta_words';
const frontmatter = (s) => s.slice(0, s.indexOf('\n---\n', 4) + 5);
const bodyOf = (s) => s.slice(frontmatter(s).length);
const samePath = (a, b) => a.replace(/[\\/]+/g, '\\').replace(/\\$/, '').toLowerCase() === b.replace(/[\\/]+/g, '\\').replace(/\\$/, '').toLowerCase();
const fmLines = (s) => frontmatter(s).replace(/\r/g, '').split('\n');

const exists = (p) => stat(p).then(() => true, () => false);
function diffLines(a, b) {
  const x = a.replace(/\r/g, '').split('\n');
  const y = b.replace(/\r/g, '').split('\n');
  const lcs = Array.from({ length: x.length + 1 }, () => new Array(y.length + 1).fill(0));
  for (let i = x.length - 1; i >= 0; i--) for (let j = y.length - 1; j >= 0; j--) lcs[i][j] = x[i] === y[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
  const removed = [];
  const added = [];
  let i = 0;
  let j = 0;
  while (i < x.length || j < y.length) {
    if (i < x.length && j < y.length && x[i] === y[j]) (i++, j++);
    else if (j < y.length && (i === x.length || lcs[i][j + 1] >= lcs[i + 1][j])) added.push(y[j++]);
    else removed.push(x[i++]);
  }
  return { removed, added };
}
const cardOf = (title) => page.locator(UI.card).filter({ has: page.locator(UI.cardTitle).getByText(title, { exact: true }) });
async function dragCard(from, to) {
  const s = await cardOf(from).boundingBox();
  const t = await cardOf(to).boundingBox();
  await page.mouse.move(s.x + s.width / 2, s.y + s.height / 2);
  await page.mouse.down();
  await page.mouse.move(s.x + s.width / 2 + 10, s.y + s.height / 2 + 6, { steps: 3 });
  await page.mouse.move(t.x + t.width * 0.2, t.y + t.height / 2, { steps: 14 });
  await page.waitForTimeout(60);
  await page.mouse.up();
}
const orderLine = async (dir) => (await readFile(join(dir, '_folder.yaml'), 'utf8')).split('\n').find((l) => l.startsWith('order:'));
function lockFile(path) {
  const ps = spawn('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
    `$f = [System.IO.File]::Open('${path.replace(/'/g, "''")}', 'Open', 'ReadWrite', 'None'); 'locked'; [Console]::In.ReadLine() | Out-Null; $f.Close()`]);
  return new Promise((ok, fail) => {
    ps.stdout.on('data', (d) => String(d).includes('locked') && ok({ release: () => new Promise((r) => { ps.on('exit', r); ps.stdin.end('\n'); }) }));
    ps.on('error', fail);
    ps.on('exit', (code) => fail(new Error(`powershell lock exited early (${code})`)));
  });
}
const kalemRunning = () =>
  Number(
    execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
      "(Get-Process kalem -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*\\kalem-dev\\kalem.exe' }).Count"], { encoding: 'utf8' }).trim() || 0,
  ) > 0;

const steps = [];
const issues = [];
const expectedIpcErrors = [];
const netLog = [];
let ipcInFlight = 0;
let ipcLastAt = 0;
const isIpcUrl = (u) => /^https?:\/\/ipc\.localhost\//.test(u) || /^ipc:\/\/localhost\//.test(u);
let page;

const manual = (why) => ({ manual: why });

async function step(name, fn) {
  const t0 = Date.now();
  try {
    const value = await fn();
    if (value && typeof value === 'object' && typeof value.manual === 'string') {
      steps.push({ name, ok: true, manual: true, ms: Date.now() - t0, detail: value.manual });
      console.log(`  MANUAL  ${name} (${Date.now() - t0} ms): ${value.manual}`);
      return value;
    }
    const detail = typeof value === 'string' ? value : undefined;
    steps.push({ name, ok: true, ms: Date.now() - t0, detail });
    console.log(`  PASS  ${name} (${Date.now() - t0} ms)${detail ? `: ${detail}` : ''}`);
    return value;
  } catch (e) {
    steps.push({ name, ok: false, ms: Date.now() - t0, detail: String(e?.message ?? e) });
    console.log(`  FAIL  ${name}: ${String(e?.message ?? e).split('\n')[0]}`);
    throw e;
  }
}

async function poll(fn, { timeout = 5000, interval = 100, what = 'condition' } = {}) {
  const end = Date.now() + timeout;
  for (;;) {
    const v = await fn().catch(() => undefined);
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out after ${timeout} ms waiting for ${what}`);
    await new Promise((r) => setTimeout(r, interval));
  }
}

async function mdFiles(dir) {
  const out = [];
  for (const e of await readdir(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...(await mdFiles(p)));
    else if (e.name.endsWith('.md')) out.push(p);
  }
  return out;
}

async function walk(dir, prefix = '') {
  const out = [];
  for (const e of await readdir(dir, { withFileTypes: true }).catch(() => [])) {
    const rel = prefix + e.name;
    if (e.isDirectory()) out.push(...(await walk(join(dir, e.name), `${rel}/`)));
    else out.push(rel);
  }
  return out;
}

function watch(p) {
  p.on('console', (m) => {
    if (m.type() === 'error') issues.push({ type: 'console.error', text: m.text() });
    if (m.type() === 'warning' && m.text().startsWith('[kalem]')) issues.push({ type: 'console.warn', text: m.text() });
    if (m.type() === 'warning' && m.text().includes('IPC custom protocol failed')) {
      issues.push({ type: 'ipc-fallback', text: m.text() });
    }
  });
  p.on('pageerror', (e) => issues.push({ type: 'pageerror', text: e.stack ?? String(e) }));
  p.on('request', (r) => {
    if (isIpcUrl(r.url())) (ipcInFlight++, (ipcLastAt = Date.now()));
  });
  p.on('requestfailed', (r) => {
    if (isIpcUrl(r.url())) (ipcInFlight = Math.max(0, ipcInFlight - 1)), (ipcLastAt = Date.now());
    if (r.failure()?.errorText !== 'net::ERR_ABORTED') {
      issues.push({ type: 'requestfailed', text: `${r.url()}: ${r.failure()?.errorText}` });
    }
  });
  p.on('requestfinished', async (req) => {
    if (isIpcUrl(req.url())) (ipcInFlight = Math.max(0, ipcInFlight - 1)), (ipcLastAt = Date.now());
    const m = /^https?:\/\/ipc\.localhost\/([^?]+)/.exec(req.url()) ?? /^ipc:\/\/localhost\/([^?]+)/.exec(req.url());
    if (!m) return;
    const res = await req.response().catch(() => null);
    const ok = res?.headers()['tauri-response'] === 'ok';
    let body = null;
    try {
      body = await res?.json();
    } catch {
      body = await res?.text().catch(() => null);
    }
    let args = req.postData();
    try {
      args = JSON.parse(args ?? 'null');
    } catch {}
    netLog.push({ type: 'invoke', cmd: decodeURIComponent(m[1]), args, [ok ? 'result' : 'error']: body, ms: req.timing().responseEnd });
  });
}

async function openNamesView() {
  const toggle = page.locator('[data-testid="contents-toggle"]');
  if ((await toggle.getAttribute('aria-expanded').catch(() => 'true')) === 'false') await toggle.click();
  await page.locator(UI.namesOpen).scrollIntoViewIfNeeded();
  await page.locator(UI.namesOpen).click();
  await page.locator(UI.namesView).waitFor({ timeout: 5000 });
}

const invoke = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);

async function gitObject(gitDir, oid) {
  const raw = inflateSync(await readFile(join(gitDir, 'objects', oid.slice(0, 2), oid.slice(2))));
  const nul = raw.indexOf(0);
  return { type: raw.subarray(0, nul).toString().split(' ')[0], body: raw.subarray(nul + 1) };
}

async function gitHead(gitDir) {
  const head = (await readFile(join(gitDir, 'HEAD'), 'utf8')).trim();
  if (!head.startsWith('ref: ')) return head;
  return (await readFile(join(gitDir, ...head.slice(5).split('/')), 'utf8')).trim();
}

async function gitFileAt(gitDir, commitBody, path) {
  let oid = /^tree ([0-9a-f]{40})$/m.exec(commitBody)[1];
  for (const part of path.split('/')) {
    const { body } = await gitObject(gitDir, oid);
    let found = null;
    for (let i = 0; i < body.length && !found; ) {
      const sp = body.indexOf(0x20, i);
      const nul = body.indexOf(0, sp);
      if (body.subarray(sp + 1, nul).toString('utf8').normalize('NFC') === part.normalize('NFC')) found = body.subarray(nul + 1, nul + 21).toString('hex');
      i = nul + 21;
    }
    if (!found) return null;
    oid = found;
  }
  return (await gitObject(gitDir, oid)).body.toString('utf8');
}

const FIXTURES = process.env.KALEM_SMOKE_FIXTURES ?? '';

async function fingerprint(dir) {
  const out = {};
  for (const rel of await walk(dir)) {
    const p = join(dir, ...rel.split('/'));
    const [bytes, st] = [await readFile(p), await stat(p)];
    out[rel] = `${createHash('sha256').update(bytes).digest('hex')} ${bytes.length} ${st.mtimeMs}`;
  }
  return out;
}

function zipEntries(buf) {
  let e = buf.length - 22;
  while (e >= 0 && buf.readUInt32LE(e) !== 0x06054b50) e--;
  if (e < 0) throw new Error('not a zip: no end-of-central-directory record');
  const n = buf.readUInt16LE(e + 10);
  let p = buf.readUInt32LE(e + 16);
  const out = new Map();
  for (let i = 0; i < n; i++) {
    if (buf.readUInt32LE(p) !== 0x02014b50) throw new Error(`bad central directory entry #${i}`);
    const nlen = buf.readUInt16LE(p + 28);
    out.set(buf.toString('utf8', p + 46, p + 46 + nlen), { method: buf.readUInt16LE(p + 10), csize: buf.readUInt32LE(p + 20), off: buf.readUInt32LE(p + 42) });
    p += 46 + nlen + buf.readUInt16LE(p + 30) + buf.readUInt16LE(p + 32);
  }
  return out;
}

function zipRead(buf, entries, name) {
  const en = entries.get(name);
  if (!en) throw new Error(`no entry ${name} in the zip`);
  const start = en.off + 30 + buf.readUInt16LE(en.off + 26) + buf.readUInt16LE(en.off + 28);
  const data = buf.subarray(start, start + en.csize);
  return en.method === 8 ? inflateRawSync(data) : data;
}

function outlineProblems(tree, outline) {
  const out = [];
  const check = (at, node, want) => {
    if (!node) return void out.push(`${at}: missing ${want.title}`);
    const here = `${at}/${want.title}`;
    if (node.title !== want.title) out.push(`${at}: title ${JSON.stringify(node.title)} != ${JSON.stringify(want.title)}`);
    if (node.kind !== want.kind) out.push(`${here}: kind ${node.kind} != ${want.kind}`);
    for (const k of ['label', 'status', 'synopsis']) {
      if (k in want && (node[k] ?? null) !== (want[k] ?? null)) out.push(`${here}: ${k} ${JSON.stringify(node[k])} != ${JSON.stringify(want[k])}`);
    }
    if (want.keywords && JSON.stringify(node.keywords) !== JSON.stringify(want.keywords)) out.push(`${here}: keywords ${JSON.stringify(node.keywords)} != ${JSON.stringify(want.keywords)}`);
    if (want.compile !== undefined && node.compile !== want.compile) out.push(`${here}: compile ${node.compile} != ${want.compile}`);
    if (want.children) list(here, node.children, want.children);
  };
  const list = (at, nodes, want) => {
    if (nodes.length !== want.length) out.push(`${at}: ${nodes.length} children [${nodes.map((n) => n.title)}] != ${want.length} [${want.map((n) => n.title)}]`);
    want.forEach((w, i) => check(at, nodes[i], w));
  };
  list('manuscript', tree.manuscript.children, outline.manuscript);
  list('trash', tree.trash, outline.trash);
  return out;
}

const loadImage = (url) =>
  page.evaluate(
    (u) =>
      new Promise((res) => {
        const img = new Image();
        img.onload = () => res({ ok: true, width: img.naturalWidth });
        img.onerror = () => res({ ok: false, width: 0 });
        img.src = u;
      }),
    url,
  );

async function openRow(base) {
  const row = page.locator(UI.row(base));
  for (let i = 0; i < 8 && !(await row.isVisible().catch(() => false)); i++) {
    const folded = page.locator(`${UI.tree} [role="treeitem"][aria-expanded="false"]`).first();
    if (!(await folded.count())) break;
    await folded.click();
  }
  await row.click();
}

async function typingLatency(text) {
  await page.evaluate(() => {
    const samples = [];
    const ch = new MessageChannel();
    ch.port1.onmessage = (e) => samples.push(performance.now() - e.data);
    const onKey = () => {
      const t0 = performance.now();
      requestAnimationFrame(() => ch.port2.postMessage(t0));
    };
    addEventListener('keydown', onKey, true);
    window.__smokeProbe = { samples, stop: () => removeEventListener('keydown', onKey, true) };
  });
  await page.keyboard.type('warm up ', { delay: 25 });
  await page.evaluate(() => window.__smokeProbe.samples.splice(0));
  await page.keyboard.type(text, { delay: 25 });
  await page.waitForTimeout(200);
  const samples = await page.evaluate(() => (window.__smokeProbe.stop(), window.__smokeProbe.samples));
  const sorted = [...samples].sort((a, b) => a - b);
  const at = (p) => sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1))];
  return { n: samples.length, p50: at(50), p95: at(95), max: sorted.at(-1) };
}

const TYPES = { html: 'text/html; charset=utf-8', png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', css: 'text/css', pdf: 'application/pdf', txt: 'text/plain; charset=utf-8' };

function serveFolder(root) {
  const server = createServer(async (req, res) => {
    const rel = decodeURIComponent((req.url ?? '/').split('?')[0]).replace(/^\/+/, '');
    const file = resolve(root, rel);
    if (!file.startsWith(resolve(root)) || !(await exists(file))) {
      res.writeHead(404, { 'content-type': 'text/plain' }).end('not found');
      return;
    }
    const bytes = await readFile(file);
    res.writeHead(200, { 'content-type': TYPES[file.split('.').pop().toLowerCase()] ?? 'application/octet-stream', 'content-length': bytes.length }).end(bytes);
  });
  return new Promise((ok, fail) => {
    server.once('error', fail);
    server.listen(0, '127.0.0.1', () => ok({ port: server.address().port, close: () => new Promise((r) => server.close(() => r())) }));
  });
}

async function intoProject(title) {
  const tree = page.locator(UI.tree);
  const recent = page.locator(UI.recentItem).filter({ hasText: title }).first();
  await tree.or(recent).first().waitFor({ timeout: 10_000 });
  if (await tree.isVisible()) {
    const open = (await page.locator('[data-testid="crumb"] strong').textContent().catch(() => null))?.trim();
    if (open === title) return;
    await page.locator('[data-testid="project-menu-open"]').click();
    await page.locator('[data-testid="project-close"]').click();
  }
  await recent.click();
  await tree.waitFor({ timeout: 10_000 });
}

async function reloadInto(title) {
  await page.reload({ waitUntil: 'load' });
  await intoProject(title);
}

async function closedPort() {
  const s = await serveFolder(tmpdir());
  const port = s.port;
  await s.close();
  return port;
}

function devCopyStartTime() {
  const ps = "(Get-Process kalem -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*\\kalem-dev\\kalem.exe' } | Select-Object -First 1).StartTime.ToString('o')";
  const out = execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', ps], { encoding: 'utf8', timeout: 30000 });
  const at = parseProcessStart(out);
  if (at === null) throw new Error(`unreadable process start: ${out.slice(0, 80)}`);
  return at;
}

async function launchToVisible(p) {
  const launchedAt = devCopyStartTime();
  const vis = await p.evaluate(() => {
    const lcp = performance.getEntriesByType('largest-contentful-paint');
    const fcp = performance.getEntriesByType('paint').find((e) => e.name === 'first-contentful-paint');
    const first = lcp.length ? lcp[lcp.length - 1].startTime : fcp ? fcp.startTime : null;
    return {
      at: first === null ? null : Math.round(performance.timeOrigin + first),
      screen: document.querySelector('[data-testid="welcome"]') ? 'welcome' : document.querySelector('[data-testid="spine-write"]') ? 'project' : 'unknown',
    };
  });
  if (vis.at === null) return { na: 'no paint timing in the page' };
  const ms = Math.round(vis.at - launchedAt);
  if (ms < 0 || ms > 600_000) return { na: `the app started ${ms < 0 ? 'after the paint (?)' : 'over 10 min before the smoke'}: relaunch with --launch for a number` };
  return { screen: vis.screen, ms };
}

async function main() {
  await mkdir(OUT, { recursive: true });
  console.log(`kalem real-app smoke: CDP 127.0.0.1:${PORT}, artifacts in ${OUT}`);

  const browser = await step('connect over CDP', async () => {
    const b = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`, { timeout: 10_000 });
    return b;
  }).catch(async (e) => {
    console.log(`\nIs kalem.exe running with CDP? Start it with: scripts/run-win.sh --cdp\n${e.message}`);
    await writeFile(join(OUT, 'report.json'), JSON.stringify({ ok: false, port: PORT, steps, issues, error: String(e?.message ?? e) }, null, 2));
    process.exit(2);
  });

  const pages = browser.contexts().flatMap((c) => c.pages());
  if (argv.has('--probe')) {
    console.log(`  pages: ${pages.map((p) => p.url()).join(', ') || '(none)'}`);
    await browser.close();
    return 0;
  }
  if (FLAVOUR === 'ai') return mainAi(browser, pages);

  let project;
  let failed = false;
  let closed = false;
  let themeCleanup = null;
  let userAgent = null;
  let m6aEpub = null;
  let startupRecord = null;
  let log = [];
  try {
    await step('find the app page', async () => {
      page = pages.find((p) => /^(https?:\/\/tauri\.localhost|tauri:\/\/localhost|http:\/\/127\.0\.0\.1:5173)/.test(p.url())) ?? pages[0];
      if (!page) throw new Error('no page in the WebView2 browser');
      watch(page);
      userAgent = await page.evaluate(() => navigator.userAgent).catch(() => null);
      const vis = await page.evaluate(() => document.visibilityState).catch(() => '?');
      return `${page.url()} (${userAgent}; ${vis})`;
    });

    await step('M10 #29: the alpha note dismissed if present; updates disabled (profile); plugin:updater|check refused', async () => {
      const note = page.locator('[data-testid="alpha-note-ok"]');
      const had = (await note.count()) > 0;
      if (had) await note.click();
      const st = await invoke('update_status', {});
      if (st.state !== 'disabled' || st.disabled !== 'profile') throw new Error(`update_status: ${JSON.stringify(st)}`);
      expectedIpcErrors.push({ cmd: 'plugin:updater|check', kind: undefined });
      const raw = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('plugin:updater|check', {}).then(() => 'resolved', (e) => String(e)));
      if (raw === 'resolved') throw new Error('plugin:updater|check resolved: the webview has an updater permission');
      if (!/not allowed/i.test(raw)) throw new Error(`plugin:updater|check failed, but not by the ACL: ${raw.slice(0, 120)}`);
      return `${st.version} (${st.channel}); note ${had ? 'dismissed' : 'already seen'}; disabled: ${st.disabled}; raw call: ${raw.slice(0, 60)}`;
    });

    await step('startup timing', async () => {
      const t = await page.evaluate(() => {
        const n = performance.getEntriesByType('navigation')[0];
        return n ? { dcl: Math.round(n.domContentLoadedEventEnd), load: Math.round(n.loadEventEnd) } : null;
      });
      const nav = t ? `DOMContentLoaded ${t.dcl} ms, load ${t.load} ms` : 'n/a';
      const s = await launchToVisible(page).catch((e) => ({ na: String(e?.message ?? e) }));
      if (s.na) return `${nav}; launch→visible n/a (${s.na})`;
      const { budget, userSet } = startupBudget(process.env.KALEM_STARTUP_BUDGET_MS);
      const verdict = startupVerdict(s.ms, budget, userSet);
      const version = (await invoke('update_status', {}).catch(() => null))?.version ?? 'unknown';
      startupRecord = { screen: s.screen, ms: s.ms, budget, userSet, verdict, version };
      const trend = join(dirname(OUT), 'startup-trend.csv');
      const header = (await stat(trend).then(() => false, () => true)) ? TREND_HEADER + '\n' : '';
      await appendFile(trend, header + trendLine(new Date().toISOString(), version, s.ms) + '\n');
      const line = `launch→${s.screen} visible ${s.ms} ms (budget ${budget} ms${userSet ? ', yours' : ', warn-only'}); trend: ${trend}`;
      if (verdict === 'fail') throw new Error(`${line}: OVER BUDGET`);
      if (verdict === 'warn') console.log(`WARNING: startup ${s.ms} ms is over the ${budget} ms budget (warn-only; set KALEM_STARTUP_BUDGET_MS to enforce one)`);
      return `${nav}; ${line}`;
    });

    let systemFonts = [];
    await step('P1 #16: fonts_list returns the installed families (raw IPC, no project needed)', async () => {
      await invoke('project_close', {}).catch(() => {});
      systemFonts = await invoke('fonts_list', {});
      if (!Array.isArray(systemFonts) || !systemFonts.length) throw new Error(`fonts_list: ${JSON.stringify(systemFonts)}`);
      const names = systemFonts.map((f) => f.family);
      if (!names.includes('Segoe UI')) throw new Error(`no "Segoe UI" in ${names.length} families: ${names.slice(0, 20).join(', ')}…`);
      const key = (n) => n.toLowerCase();
      const sorted = [...names].sort((a, b) => (key(a) < key(b) ? -1 : key(a) > key(b) ? 1 : 0));
      if (new Set(names.map((n) => n.toLowerCase())).size !== names.length) throw new Error('a family is listed twice');
      if (names.some((n) => !n.trim() || n.startsWith('.'))) throw new Error('a blank or hidden family name is listed');
      const mono = systemFonts.filter((f) => f.monospace).map((f) => f.family);
      const again = await invoke('fonts_list', {});
      if (JSON.stringify(again) !== JSON.stringify(systemFonts)) throw new Error('a second call returned another list (not cached?)');
      if (names.join('\u0000') !== sorted.join('\u0000')) throw new Error(`not sorted case-insensitively: ${names.slice(0, 12).join(', ')}…`);
      return `${names.length} families, sorted, monospace e.g. ${mono.slice(0, 3).join(', ')}`;
    });

    project = { path: join(tmpdir(), `kalem-smoke-${Date.now()}`), title: `Smoke ${new Date().toISOString().slice(0, 19)}` };
    await step('project_create (raw IPC) writes kalem.yaml', async () => {
      await invoke('project_close', {}).catch(() => {});
      const snap = await invoke('project_create', { path: project.path, title: project.title });
      await stat(join(project.path, 'kalem.yaml'));
      await stat(join(project.path, 'manuscript', '_folder.yaml'));
      await invoke('project_close', {});
      return `${snap.project.root}`;
    });

    await step('M3 #1: history location (.git in a plain project; a per-device store under a Syncthing folder)', async () => {
      await invoke('project_open', { path: project.path });
      const plain = await invoke('history_status', {});
      if (!plain.enabled || plain.location !== 'project') throw new Error(`plain project: ${JSON.stringify(plain)}`);
      if (!samePath(plain.git_dir, join(project.path, '.git'))) throw new Error(`git_dir ${plain.git_dir}, expected ${join(project.path, '.git')}`);
      await poll(() => exists(join(project.path, '.git')), { what: '<project>\\.git' });
      await invoke('project_close', {});
      const sync = join(tmpdir(), `kalem-smoke-sync-${Date.now()}`);
      await mkdir(join(sync, '.stfolder'), { recursive: true });
      const novel = join(sync, 'Novel');
      let store;
      const repos = join(process.env.LOCALAPPDATA ?? '', 'ink.kalem', 'profiles', 'dev', 'repos');
      try {
        await invoke('project_create', { path: novel, title: 'Synced novel' });
        const st = await invoke('history_status', {});
        store = st.git_dir;
        if (!st.enabled || st.location !== 'device') throw new Error(`synced project: ${JSON.stringify(st)}`);
        if (!store.toLowerCase().replace(/\//g, '\\').startsWith(repos.toLowerCase())) throw new Error(`store ${store} is not under ${repos}`);
        if (await exists(join(novel, '.git'))) throw new Error('the synced project got a .git (dir or gitfile)');
        await invoke('project_close', {});
        if (await exists(join(novel, '.git'))) throw new Error('the synced project got a .git on close');
        return `plain: ${plain.git_dir}; synced: ${store}`;
      } finally {
        await invoke('project_close', {}).catch(() => {});
        const id = /^id: *"?([^"\r\n]+)"?/m.exec(await readFile(join(novel, 'kalem.yaml'), 'utf8').catch(() => ''))?.[1];
        if (!store && id) store = join(repos, `${id}.git`);
        await rm(sync, { recursive: true, force: true }).catch(() => {});
        if (store) await rm(store, { recursive: true, force: true }).catch(() => {});
      }
    });

    await step('reload (after project_close) starts on Welcome; open it from Recent', async () => {
      await page.reload({ waitUntil: 'load' });
      const recent = page.locator(UI.recentItem).filter({ hasText: project.title }).first();
      await recent.waitFor({ timeout: 10_000 });
      if (await page.locator(UI.tree).count()) throw new Error('a project reopened after project_close');
      await recent.click();
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
    });

    await step('alpha.2: with the project open, a reload (a fresh start) reopens it by itself, with no Welcome', async () => {
      await page.addInitScript(() => {
        window.__welcomeSeen = false;
        new MutationObserver(() => {
          if (document.querySelector('[data-testid="welcome"]')) window.__welcomeSeen = true;
        }).observe(document, { childList: true, subtree: true });
      });
      const since = netLog.length;
      await page.reload({ waitUntil: 'load' });
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      if (await page.evaluate(() => window.__welcomeSeen)) throw new Error('Welcome showed before the project reopened');
      const done = await poll(
        async () => {
          const dev = await page.evaluate(() => window.__kalemIpcLog ?? null).catch(() => null);
          const d = (dev ?? netLog.slice(since)).filter((e) => e.cmd === 'project_startup_done').map((e) => e.args);
          return d.length ? d : undefined;
        },
        { what: 'project_startup_done after the reload' },
      );
      if (JSON.stringify(done.at(-1)) !== JSON.stringify({ opened: true })) throw new Error(`project_startup_done: ${JSON.stringify(done)}`);
      return 'reopened at start';
    });

    let file;
    await step('create a scene via the UI', async () => {
      await page.locator(UI.newScene).click();
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      file = await poll(async () => (await mdFiles(join(project.path, 'manuscript')))[0], { what: 'a new .md file' });
      return file;
    });

    const before = await readFile(file, 'utf8');
    await step('type and autosave to disk', async () => {
      await page.locator(UI.editor).first().click();
      await page.keyboard.type(TYPED, { delay: 15 });
      const t0 = Date.now();
      const after = await poll(async () => {
        const text = await readFile(file, 'utf8');
        return text.includes(TYPED) ? text : undefined;
      }, { timeout: 6000, what: 'the typed text on disk' });
      const fm = (s) => s.slice(0, s.indexOf('\n---\n', 4) + 5);
      if (fm(after) !== fm(before)) throw new Error('frontmatter bytes changed on a body save');
      return `on disk ${Date.now() - t0} ms after the last key`;
    });

    await step('IPC log has doc_write', async () => {
      const log = await ipcLog();
      const writes = log.filter((e) => e.cmd === 'doc_write');
      if (!writes.length) throw new Error(`no doc_write in ${log.length} IPC entries`);
      return `${writes.length} doc_write, ${log.length} entries total`;
    });

    await step('M3 #2: idle checkpoint (KALEM_CHECKPOINT_IDLE_SECS=3)', async () => {
      const before = await invoke('history_list', { id: null });
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+End');
      await page.keyboard.type(' Idle checkpoint.', { delay: 15 });
      await poll(async () => (await readFile(file, 'utf8')).includes('Idle checkpoint.'), { what: 'the text on disk' });
      const t0 = Date.now();
      const list = await poll(async () => {
        const l = await invoke('history_list', { id: null });
        const st = await invoke('history_status', {});
        const fresh = l.slice(0, l.length - before.length);
        return fresh.some((v) => v.kind === 'checkpoint' && v.reason === 'idle') && !st.pending ? l : undefined;
      }, { timeout: 20_000, interval: 500, what: 'an idle checkpoint (was kalem.exe started with KALEM_CHECKPOINT_IDLE_SECS=3?)' });
      return `${list.length - before.length} new version(s), idle checkpoint ${Date.now() - t0} ms after the save`;
    });

    const sceneId = (await readFile(file, 'utf8')).match(/^id: *(\S+)/m)?.[1];
    await step('Status ▸ Draft from the row menu writes only `status: draft`', async () => {
      const base = file.split(/[\\/]/).pop();
      const before = await readFile(file, 'utf8');
      const row = page.locator(UI.row(base));
      await row.hover();
      await row.locator(UI.rowMenu).click();
      if (!(await page.locator(UI.menuStatusDraft).isVisible())) await page.locator(UI.menuStatus).click();
      await page.locator(UI.menuStatusDraft).click();
      const after = await poll(async () => {
        const text = await readFile(file, 'utf8');
        return /^status: draft$/m.test(text) ? text : undefined;
      }, { what: 'status: draft in the frontmatter' });
      const a = fmLines(before);
      const b = fmLines(after);
      const added = b.filter((l) => !a.includes(l));
      const removed = a.filter((l) => !b.includes(l));
      if (added.join() !== 'status: draft' || removed.some((l) => !l.startsWith('status:'))) {
        throw new Error(`expected only the status line to change: +${JSON.stringify(added)} -${JSON.stringify(removed)}`);
      }
      if (after.slice(frontmatter(after).length) !== before.slice(frontmatter(before).length)) throw new Error('the body changed');
      if ((await row.getAttribute('data-status')) !== 'draft') throw new Error('the row has no data-status="draft"');
      return removed.length ? `${removed[0]} -> status: draft` : 'status: draft added';
    });

    await step('live styling hides ** off the caret line', async () => {
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+End');
      await page.keyboard.press('Enter');
      await page.keyboard.type('Smoke **bold** line.', { delay: 15 });
      await page.keyboard.press('ArrowUp');
      const text = await poll(async () => {
        const lines = await page.locator(UI.line).allTextContents();
        return lines.find((l) => l.includes('Smoke') && l.includes('bold'));
      }, { what: 'the typed line' });
      if (text.includes('**')) throw new Error(`markup visible off the caret line: ${JSON.stringify(text)}`);
      await page.screenshot({ path: join(OUT, 'smoke-live.png') });
      await poll(async () => (await readFile(file, 'utf8')).includes('Smoke **bold** line.'), { what: 'the bytes on disk unchanged by styling' });
      return JSON.stringify(text);
    });

    await step('Ctrl+. enters focus mode in real fullscreen; Esc leaves it', async () => {
      const full = () => invoke('plugin:window|is_fullscreen', { label: 'main' });
      if (await full()) throw new Error('already fullscreen before Ctrl+.');
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+Period');
      await poll(async () => (await page.locator(UI.app).getAttribute('data-focus')) === 'true', { what: 'data-focus=true' });
      await poll(full, { what: 'is_fullscreen to be true' });
      await page.waitForTimeout(400);
      await page.screenshot({ path: join(OUT, 'smoke-focus.png') });
      await page.keyboard.press('Escape');
      await poll(async () => (await page.locator(UI.app).getAttribute('data-focus')) === 'false', { what: 'data-focus=false' });
      await poll(async () => !(await full()), { what: 'is_fullscreen to be false' });
    });

    await step('frameless title bar: window buttons visible, bar is a drag region', async () => {
      for (const sel of [UI.windowMin, UI.windowMax, UI.windowClose]) {
        if (!(await page.locator(sel).isVisible())) throw new Error(`${sel} is not visible`);
      }
      const bar = await page.locator(UI.windowClose).evaluate((el) => {
        let n = el.parentElement;
        while (n && !n.hasAttribute('data-tauri-drag-region')) n = n.parentElement;
        return n ? { tag: n.tagName, height: n.getBoundingClientRect().height, buttonDrag: el.hasAttribute('data-tauri-drag-region') } : null;
      });
      if (!bar) throw new Error('no ancestor of the close button carries data-tauri-drag-region');
      if (bar.buttonDrag) throw new Error('the close button itself is a drag region');
      const decorated = await invoke('plugin:window|is_decorated', { label: 'main' }).catch(() => null);
      return `bar <${bar.tag.toLowerCase()}> ${Math.round(bar.height)} px, native decorations: ${decorated}`;
    });

    const manuscript = join(project.path, 'manuscript');
    await step('external edit reloads the clean doc (real watcher)', async () => {
      const text = await readFile(file, 'utf8');
      await writeFile(file, text.replace(TYPED, `${TYPED} Edited outside.`));
      await poll(async () => (await page.locator(UI.editor).first().innerText()).includes('Edited outside.'), {
        timeout: 8000,
        what: 'the editor to show the external edit',
      });
    });

    let second;
    await step('Alt+Up reorders: one line of _folder.yaml changes', async () => {
      await page.locator(UI.newScene).click();
      second = await poll(async () => (await mdFiles(manuscript)).find((f) => f !== file), { what: 'a second .md file' });
      const base = second.split(/[\\/]/).pop();
      const ids = (line) => (line ?? '').replace(/^order:\s*\[|\]\s*$/g, '').split(',').map((x) => x.trim()).filter(Boolean);
      const orderBefore = await poll(async () => {
        const o = await orderLine(manuscript);
        return ids(o).length === 2 ? o : undefined;
      }, { what: 'both scenes in the order line' });
      const before = await readFile(join(manuscript, '_folder.yaml'), 'utf8');
      await page.locator(UI.row(base)).focus();
      await page.keyboard.press('Alt+ArrowUp');
      const orderAfter = await poll(async () => {
        const o = await orderLine(manuscript);
        return o !== orderBefore ? o : undefined;
      }, { what: 'the order line to change' });
      const after = await readFile(join(manuscript, '_folder.yaml'), 'utf8');
      const a = before.split('\n');
      const b = after.split('\n');
      const changed = b.filter((l, i) => l !== a[i]).length;
      if (a.length !== b.length || changed !== 1) throw new Error(`expected a one-line diff, got ${changed} lines:\n${before}\n---\n${after}`);
      if (ids(orderAfter).join() !== ids(orderBefore).reverse().join()) throw new Error(`expected the order reversed: ${orderBefore} -> ${orderAfter}`);
      return `${orderBefore} -> ${orderAfter}`;
    });

    const m2 = {};
    await step('M2: two chapters with scenes (raw IPC), reopened from Recent', async () => {
      const tree = await invoke('binder_tree', {});
      const root = tree.manuscript.id;
      const make = async (parent, kind, title) => (await invoke('node_create', { parent, kind, title, index: null, template: null })).id;
      m2.chA = await make(root, 'folder', 'Bab Satu');
      m2.chB = await make(root, 'folder', 'Bab Dua');
      m2.pagi = await make(m2.chA, 'doc', 'Pagi');
      m2.siang = await make(m2.chA, 'doc', 'Siang');
      m2.malam = await make(m2.chB, 'doc', 'Malam');
      await invoke('doc_set_meta', { id: m2.pagi, patch: { status: 'draft' } });
      await invoke('doc_set_meta', { id: m2.siang, patch: { status: 'todo' } });
      await invoke('doc_set_meta', { id: m2.malam, patch: { status: 'draft' } });
      await reloadInto(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      await page.locator(UI.row('Siang.md')).waitFor({ timeout: 10_000 });
      return `chapters ${m2.chA}, ${m2.chB}`;
    });

    const chA = join(manuscript, 'Bab Satu', '_folder.yaml');
    await step('M2: a corkboard drag = the binder reorder (one _folder.yaml line; Alt+Down restores, Alt+Up reproduces)', async () => {
      await page.locator(UI.row('Pagi.md')).click();
      await page.locator('[data-testid="scene-title"]').filter({ hasText: 'Pagi' }).waitFor({ timeout: 5000 });
      await page.keyboard.press('Control+2');
      await page.locator(UI.corkboard).waitFor({ timeout: 5000 });
      await cardOf('Siang').waitFor();
      await page.waitForFunction(() =>
        document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity),
      );
      const original = await readFile(chA, 'utf8');
      await dragCard('Siang', 'Pagi');
      const dragged = await poll(async () => {
        const t = await readFile(chA, 'utf8');
        return t !== original ? t : undefined;
      }, { what: 'the corkboard drag to reach _folder.yaml' });
      const d = diffLines(original, dragged);
      if (d.removed.length !== 1 || d.added.length !== 1 || !d.added[0].startsWith('order:')) {
        throw new Error(`expected only the order line to change: ${JSON.stringify(d)}`);
      }
      const titles = await page.locator(UI.cardTitle).allInnerTexts();
      if (titles.join() !== 'Siang,Pagi') throw new Error(`cards after the drag: ${titles.join()}`);
      await page.locator(UI.row('Siang.md')).focus();
      await page.keyboard.press('Alt+ArrowDown');
      await poll(async () => (await readFile(chA, 'utf8')) === original, { what: 'Alt+Down to restore the original bytes' });
      await page.locator(UI.row('Siang.md')).focus();
      await page.keyboard.press('Alt+ArrowUp');
      await poll(async () => (await readFile(chA, 'utf8')) === dragged, { what: 'Alt+Up to reproduce the dragged bytes' });
      return `${d.removed[0]} -> ${d.added[0]}`;
    });

    await step('M2: a synopsis typed on a card changes only the synopsis: line of that .md', async () => {
      const md = join(manuscript, 'Bab Satu', 'Pagi.md');
      const before = await readFile(md, 'utf8');
      await cardOf('Pagi').focus();
      await page.keyboard.press('F2');
      await page.locator(UI.cardSynopsisInput).waitFor();
      await page.locator(UI.cardSynopsisInput).fill('Pagi yang tenang di pelabuhan.');
      await page.keyboard.press('Enter');
      const after = await poll(async () => {
        const t = await readFile(md, 'utf8');
        return /^synopsis:/m.test(t) ? t : undefined;
      }, { what: 'synopsis: in the frontmatter' });
      const d = diffLines(before, after);
      const ok = d.added.length === 1 && d.added[0].startsWith('synopsis:') && d.removed.every((l) => l.startsWith('synopsis:')) && d.removed.length <= 1;
      if (!ok) throw new Error(`expected one synopsis line: ${JSON.stringify(d)}`);
      if (after.slice(frontmatter(after).length) !== before.slice(frontmatter(before).length)) throw new Error('the body changed');
      await page.locator(UI.boardUp).click();
      await cardOf('Malam').waitFor();
      await page.waitForTimeout(500);
      await page.screenshot({ path: join(OUT, 'smoke-corkboard.png') });
      return d.added[0];
    });

    await step('M2: a smart collection "status: draft" writes one collections.yaml line and lists the draft scenes', async () => {
      const yaml = join(project.path, 'collections.yaml');
      if (await exists(yaml)) throw new Error('collections.yaml exists before the first save');
      await page.locator(UI.spineCollections).click();
      await page.locator(UI.collectionNewSmart).click();
      await page.locator(UI.editor_).waitFor();
      await page.locator(UI.ceName).fill('Draft scenes');
      await page.locator(UI.ceStatusDraft).check();
      await poll(async () => /\b3\b/.test((await page.locator(UI.ceCount).innerText()) ?? ''), { what: 'the live count "3 scenes"' });
      await page.locator(UI.ceSave).click();
      const text = await poll(async () => (await exists(yaml)) && (await readFile(yaml, 'utf8')), { what: 'collections.yaml' });
      const lines = text.replace(/\r/g, '').split('\n').filter(Boolean);
      if (lines.length !== 1 || !/status: \[draft\]/.test(lines[0])) throw new Error(`collections.yaml:\n${text}`);
      await page.locator(UI.collectionRow).filter({ hasText: 'Draft scenes' }).click();
      const want = await invoke('collection_preview', { query: { text: null, regex: false, case: false, scope: [], filters: { status: ['draft'] } } });
      const ids = await poll(async () => {
        const got = await page.locator(UI.card).evaluateAll((cs) => cs.map((c) => c.getAttribute('data-node-id')));
        return got.length === want.length ? got : undefined;
      }, { what: 'the collection board' });
      const expected = [sceneId, m2.pagi, m2.malam];
      if (ids.join() !== want.join() || [...ids].sort().join() !== [...expected].sort().join()) {
        throw new Error(`board ${ids.join()} vs draft scenes ${expected.join()} (preview ${want.join()})`);
      }
      await page.keyboard.press('Control+1');
      return `${lines[0]} -> ${ids.length} cards`;
    });

    await step('trash and restore move the file', async () => {
      const base = second.split(/[\\/]/).pop();
      const row = page.locator(UI.row(base));
      await row.hover();
      await row.locator(UI.rowMenu).click();
      await page.locator(UI.menuTrash).click();
      await poll(async () => (await exists(join(project.path, 'trash', base))) && !(await exists(second)), { what: 'the file in trash/' });
      await page.locator(UI.restore).first().click();
      await poll(async () => (await exists(second)) && !(await exists(join(project.path, 'trash', base))), { what: 'the file back in manuscript/' });
    });

    await step('a locked file shows "Not saved", then recovers', async () => {
      const base = file.split(/[\\/]/).pop();
      const added = ' Saved after the lock.';
      await page.locator(UI.row(base)).click();
      const lock = await lockFile(file);
      try {
        await page.locator(UI.editor).first().click();
        await page.keyboard.press('Control+End');
        await page.keyboard.type(added);
        await poll(async () => (await page.locator(UI.saveState).getAttribute('data-state')) === 'unsaved', {
          timeout: 20_000,
          what: 'the "Not saved" state',
        });
      } finally {
        await lock.release();
      }
      const errors = (await ipcLog()).filter((e) => e.cmd === 'doc_write' && e.error !== undefined && e.error !== null);
      if (errors.length) throw new Error(`doc_write rejected instead of returning busy: ${JSON.stringify(errors[0].error)}`);
      const t0 = Date.now();
      await poll(async () => (await readFile(file, 'utf8')).includes(added), { timeout: 10_000, what: 'the text on disk after the lock' });
      await poll(async () => (await page.locator(UI.saveState).getAttribute('data-state')) === 'saved', { what: 'the "Saved" state' });
      return `saved ${Date.now() - t0} ms after the lock was released`;
    });

    const typeAtEnd = async (path, text) => {
      await page.locator(UI.row(basename(path))).click();
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+End');
      await page.keyboard.type(text, { delay: 10 });
      await poll(async () => (await readFile(path, 'utf8')).includes(text), { timeout: 8000, what: `"${text.trim()}" on disk` });
    };
    const conflictCopies = async () => (await walk(join(project.path, '.kalem', 'conflicts'))).filter((f) => !f.endsWith('.json'));

    await step('M3 #12: Ctrl+Shift+S "Before edit", type, restore it from the History view', async () => {
      await typeAtEnd(second, ' Before the snapshot.');
      const snapBody = bodyOf(await readFile(second, 'utf8'));
      const copiesBefore = await conflictCopies();
      await page.keyboard.press('Control+Shift+S');
      await page.locator(UI.snapshotSheet).waitFor({ timeout: 5000 });
      await page.locator(UI.snapshotTitle).focus();
      await page.keyboard.type('Before edit');
      await page.keyboard.press('Enter');
      await poll(async () => {
        const [v] = await invoke('history_list', { id: null });
        return v?.kind === 'snapshot' && v.title === 'Before edit';
      }, { what: 'the snapshot version' });
      await typeAtEnd(second, ' A line after the snapshot.');
      await page.keyboard.press('Control+4');
      await page.locator(UI.historyView).waitFor({ timeout: 5000 });
      await page.locator(UI.versionRow).filter({ hasText: 'Before edit' }).first().click();
      await page.locator(UI.compareView).waitFor({ timeout: 5000 });
      await page.waitForTimeout(400);
      await page.screenshot({ path: join(OUT, 'smoke-history.png') });
      const mark = (await ipcLog()).length;
      await page.locator(UI.restoreVersion).click();
      await page.locator(UI.restoreConfirm).click();
      await poll(async () => (await invoke('history_list', { id: null }))[0]?.kind === 'restore', { what: 'a new restore version' });
      await poll(async () => bodyOf(await readFile(second, 'utf8')) === snapBody, { what: "the snapshot's body on disk" });
      await page.keyboard.press('Control+1');
      await poll(async () => !(await page.locator(UI.editor).first().innerText()).includes('A line after the snapshot.'), { what: 'the editor to show the restored body' });
      await typeAtEnd(second, ' Typed after the restore.');
      const conflicts = (await ipcLog()).slice(mark).filter((e) => e.cmd === 'doc_write' && e.result?.kind === 'conflict');
      if (conflicts.length) throw new Error(`doc_write returned conflict after the restore: ${JSON.stringify(conflicts[0].result)}`);
      const copies = await conflictCopies();
      if (copies.length !== copiesBefore.length) throw new Error(`a conflict copy appeared: ${copies.join(', ')}`);
      const list = await invoke('history_list', { id: null });
      return `${list.length} versions; newest ${list.slice(0, 3).map((v) => `${v.kind}/${v.reason ?? v.title ?? ''}`).join(', ')}`;
    });

    await step('M3 #16: Replace all "ferry" → "boat" takes a before_replace checkpoint first', async () => {
      await typeAtEnd(file, ' The ferry left.');
      await typeAtEnd(second, ' The ferry came back.');
      await page.keyboard.press('Control+Shift+F');
      await page.locator(UI.searchPanel).waitFor({ timeout: 5000 });
      await page.locator(UI.searchInput).focus();
      await page.keyboard.type('ferry');
      await page.locator(UI.searchReplace).focus();
      await page.keyboard.type('boat');
      await poll(async () => /\b2\b/.test(await page.locator(UI.searchSummary).innerText()), { what: 'the summary to count 2 matches' });
      await page.locator(UI.searchReplaceAll).click();
      await page.locator(UI.searchReplaceConfirm).click();
      for (const f of [file, second]) {
        await poll(async () => {
          const body = bodyOf(await readFile(f, 'utf8'));
          return body.includes('boat') && !/ferry/i.test(body);
        }, { what: `"boat" in ${basename(f)}` });
      }
      const list = await invoke('history_list', { id: null });
      const at = list.findIndex((v) => v.kind === 'replace');
      const cp = list.findIndex((v, i) => i > at && v.kind === 'checkpoint' && v.reason === 'before_replace');
      if (at < 0 || cp < 0) throw new Error(`no replace / before_replace pair: ${list.slice(0, 5).map((v) => `${v.kind}/${v.reason}`).join(', ')}`);
      const d = await invoke('history_compare', { id: sceneId, from: list[cp].id, to: list[at].id, granularity: 'word' });
      if (!d.ops.some((o) => o.kind === 'delete' && o.text === 'ferry') || !d.ops.some((o) => o.kind === 'insert' && o.text === 'boat')) {
        throw new Error(`compare(before_replace → replace): ${JSON.stringify(d.ops.filter((o) => o.kind !== 'equal'))}`);
      }
      await page.keyboard.press('Escape');
      await page.locator(UI.searchClose).click();
      await page.locator(UI.row(basename(file))).waitFor({ timeout: 5000 });
      return `replace "${list[at].title}", compare −${d.deleted.words} +${d.inserted.words} words`;
    });

    await step('M3 #18: a Syncthing conflict copy → Conflicts → Take theirs', async () => {
      const text = await readFile(second, 'utf8');
      const theirs = 'Written on the laptop while this one was offline.\n';
      const copy = join(dirname(second), `${basename(second, '.md')}.sync-conflict-20261022-101500-ABCDEFG.md`);
      await writeFile(copy, frontmatter(text) + theirs);
      await poll(async () => !(await exists(copy)), { timeout: 8000, what: 'the copy to move into .kalem/conflicts' });
      await page.locator(UI.spineConflictsBadge).waitFor({ timeout: 8000 });
      if (await page.locator(UI.row(basename(copy))).count()) throw new Error('the copy was adopted into the binder');
      await page.keyboard.press('Control+4');
      await page.locator(UI.historyTabConflicts).click();
      await page.locator(UI.conflictRow).filter({ hasText: /Syncthing/i }).first().click();
      await page.locator(UI.conflictView).waitFor({ timeout: 5000 });
      await page.waitForTimeout(300);
      await page.screenshot({ path: join(OUT, 'smoke-conflict.png') });
      await page.locator(UI.conflictTakeTheirs).click();
      await page.locator(UI.conflictTakeTheirsConfirm).click();
      await poll(async () => bodyOf(await readFile(second, 'utf8')) === theirs, { what: "theirs' body in the scene" });
      await poll(async () => !(await conflictCopies()).some((f) => f.includes('.syncthing.')), { what: 'the copy to be gone' });
      await poll(async () => !(await page.locator(UI.spineConflictsBadge).isVisible()), { what: 'the badge to go' });
      await page.keyboard.press('Control+1');
      return basename(copy);
    });

    await step('P1 #4: Enter writes "\\n\\n" and Shift+Enter "\\\\" + "\\n" to the .md (bytes)', async () => {
      const before = new Set(await mdFiles(manuscript));
      await page.locator(UI.newScene).click();
      const fresh = await poll(async () => (await mdFiles(manuscript)).find((f) => !before.has(f)), { what: 'a new .md file' });
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      await poll(async () => (await page.locator(UI.saveState).getAttribute('data-state')) !== null, { what: 'the new scene in the editor' });
      await page.keyboard.press('Escape');
      await page.locator(UI.editor).first().click();
      await page.keyboard.type('First paragraph', { delay: 15 });
      await page.keyboard.press('Enter');
      await page.keyboard.type('Second paragraph', { delay: 15 });
      await poll(async () => bodyOf(await readFile(fresh, 'utf8')).includes('First paragraph\n\nSecond paragraph'), {
        timeout: 8000,
        what: '"First paragraph\\n\\nSecond paragraph" in the file',
      });
      await page.keyboard.press('Enter');
      await page.keyboard.type('line one', { delay: 15 });
      await page.keyboard.press('Shift+Enter');
      await page.keyboard.type('line two', { delay: 15 });
      const want = 'First paragraph\n\nSecond paragraph\n\nline one\\\nline two';
      const body = await poll(async () => {
        const b = bodyOf(await readFile(fresh, 'utf8'));
        return b.includes('line two') ? b : undefined;
      }, { timeout: 8000, what: '"line two" in the file' });
      if (body !== want && body !== `${want}\n`) throw new Error(`body bytes: ${JSON.stringify(body)}, expected ${JSON.stringify(want)}`);
      if (!body.includes('line one\\\nline two')) throw new Error('no backslash hard break');
      return `${basename(fresh)}: ${JSON.stringify(body)}`;
    });

    await step('P1 #16: a system font from Settings › Writing applies to the editor (smoke-writing.png)', async () => {
      await page.locator(UI.row(basename(file))).click();
      await page.locator(UI.editor).first().waitFor({ timeout: 5000 });
      await page.keyboard.press('Control+Comma');
      await page.locator(UI.settingsWriting).waitFor({ timeout: 5000 });
      await page.locator(UI.settingsWriting).scrollIntoViewIfNeeded();
      const family = systemFonts.some((f) => f.family === 'Georgia') ? 'Georgia' : 'Segoe UI';
      const option = page.locator(`${UI.fontOption}[data-font="system:${family}"]`);
      await page.locator(UI.fontButton).click();
      await page.locator(UI.fontSearch).waitFor({ timeout: 5000 });
      await page.keyboard.type(family, { delay: 10 });
      await option.waitFor({ timeout: 8000 });
      await option.click();
      const prose = await poll(async () => {
        const f = await page.locator(UI.editor).first().evaluate((el) => getComputedStyle(el).fontFamily);
        return f.replace(/["']/g, '').startsWith(family) ? f : undefined;
      }, { what: `.cm-content's font-family to start with ${family}` });
      const widths = await page.evaluate((fam) => {
        const ctx = document.createElement('canvas').getContext('2d');
        const sample = 'Lantern ferry at dusk, WMmil 0123456789';
        const width = (font) => {
          ctx.font = font;
          return ctx.measureText(sample).width;
        };
        return { face: width(`18px "${fam}", monospace`), fallback: width('18px monospace') };
      }, family);
      if (Math.abs(widths.face - widths.fallback) < 0.5) {
        throw new Error(`${family} renders like the monospace fallback (${widths.face.toFixed(1)} px vs ${widths.fallback.toFixed(1)} px): not installed or not resolved`);
      }
      await page.waitForTimeout(300);
      await page.screenshot({ path: join(OUT, 'smoke-writing.png') });
      await page.locator(UI.typographyReset).scrollIntoViewIfNeeded();
      await page.locator(UI.typographyReset).click();
      await poll(async () => /Literata/.test(await page.locator(UI.editor).first().evaluate((el) => getComputedStyle(el).fontFamily)), { what: 'Literata back' });
      await page.keyboard.press('Escape');
      return `${prose} (measured ${widths.face.toFixed(1)} px vs monospace ${widths.fallback.toFixed(1)} px)`;
    });

    await step('P1 #19: typing 20/10/2026 into a date field shows "20 Oct 2026" and writes 2026-10-20', async () => {
      const snap = await invoke('project_open', { path: project.path });
      const fields = snap.project.fields.filter((f) => f.key !== 'revised_on');
      await invoke('fields_set', { fields: [...fields, { key: 'revised_on', name: 'Revised on', type: 'date', options: [], reserved: false }] });
      await reloadInto(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      await page.locator(UI.row(basename(file))).click();
      const toggle = page.locator(UI.detailsToggle);
      await toggle.waitFor({ timeout: 5000 });
      if ((await toggle.getAttribute('aria-expanded')) !== 'true') await toggle.click();
      const input = page.locator(UI.dateField('revised_on'));
      if (!(await input.isVisible())) {
        const addField = page.locator('[data-testid="inspector-add-field"]');
        await addField.waitFor({ timeout: 5000 });
        await addField.click();
        await page.locator('[data-testid="inspector-add-field-choice"][data-key="revised_on"]').click();
      }
      await input.waitFor({ timeout: 5000 });
      if (await page.locator('input[type="date"]').count()) throw new Error('a native date input is on screen');
      await input.click();
      await page.keyboard.press('Control+a');
      await page.keyboard.type('20/10/2026', { delay: 15 });
      await page.keyboard.press('Enter');
      await poll(async () => (await input.inputValue()) === '20 Oct 2026', { what: 'the box to show "20 Oct 2026"' });
      const text = await poll(async () => {
        const t = await readFile(file, 'utf8');
        return /^ {2}revised_on: "?2026-10-20"?\r?$/m.test(frontmatter(t)) ? t : undefined;
      }, { what: 'revised_on: 2026-10-20 in the frontmatter' });
      const line = frontmatter(text).split('\n').find((l) => l.includes('revised_on'));
      await toggle.click();
      return `${line.trim()}; shown as "${await input.inputValue().catch(() => '20 Oct 2026')}"`;
    });

    await step('M4 #20: names_generate ja × 20 (raw IPC) gives 20 distinct names, some with macrons', async () => {
      let macron = [];
      let draws = 0;
      while (!macron.length && draws < 6) {
        draws++;
        const names = await invoke('names_generate', { filter: { cultures: ['ja'], gender: 'any', commonness: 'any', count: 20, mix: false, seed: null, fixed: null } });
        const displays = names.map((n) => n.display);
        if (names.length !== 20 || new Set(displays).size !== 20) throw new Error(`${names.length} names, ${new Set(displays).size} distinct: ${displays.join(', ')}`);
        if (names.some((n) => n.order !== 'family-given' || n.parts[0].kind !== 'family')) throw new Error('a Japanese name is not family first');
        macron = displays.filter((d) => /[āēīōūĀĒĪŌŪ]/.test(d));
      }
      if (!macron.length) throw new Error(`no macron in ${draws} lists of 20`);
      return `${macron.length}/20 with macrons (list ${draws}), e.g. ${macron.slice(0, 3).join(', ')}`;
    });

    let tokioScene;
    const CODEX_TYPED = 'Tokio rowed. Tokio waited.';
    await step('M4 #16: select "Tokio", Ctrl+Shift+E, Enter: codex\\characters\\Tokio.md, both marked, the scene bytes kept (smoke-codex.png)', async () => {
      const before = new Set(await mdFiles(manuscript));
      await page.locator(UI.newScene).click();
      tokioScene = await poll(async () => (await mdFiles(manuscript)).find((f) => !before.has(f)), { what: 'a new .md file' });
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      await poll(async () => (await page.locator(UI.saveState).getAttribute('data-state')) !== null, { what: 'the new scene in the editor' });
      await page.keyboard.press('Escape');
      await page.locator(UI.editor).first().click();
      await page.keyboard.type(CODEX_TYPED, { delay: 15 });
      const saved = await poll(async () => {
        const t = await readFile(tokioScene, 'utf8');
        return bodyOf(t).replace(/\n$/, '') === CODEX_TYPED ? t : undefined;
      }, { timeout: 8000, what: 'the typed text on disk' });
      await page.keyboard.press('Home');
      for (let i = 0; i < 5; i++) await page.keyboard.press('Shift+ArrowRight');
      const sel = await page.evaluate(() => getSelection().toString());
      if (sel !== 'Tokio') throw new Error(`selected ${JSON.stringify(sel)}`);
      await page.keyboard.press('Control+Shift+E');
      await page.locator(UI.codexCreate).waitFor({ timeout: 5000 });
      const name = await page.locator(UI.codexCreateName).inputValue();
      if (name !== 'Tokio') throw new Error(`the name box says ${JSON.stringify(name)}`);
      const t0 = Date.now();
      await page.keyboard.press('Enter');
      const entry = join(project.path, 'codex', 'characters', 'Tokio.md');
      const text = await poll(async () => (await exists(entry)) && (await readFile(entry, 'utf8')), { timeout: 5000, what: entry });
      if (!/^title: Tokio\r?$/m.test(frontmatter(text))) throw new Error(`no "title: Tokio" line:\n${text}`);
      if (!/^kind: character\r?$/m.test(frontmatter(text))) throw new Error(`no "kind: character" line:\n${text}`);
      await poll(async () => (await page.locator(UI.mark).filter({ hasText: /^Tokio$/ }).count()) === 2, { timeout: 3000, what: 'both "Tokio" marked' });
      const ms = Date.now() - t0;
      const templates = (await readdir(join(project.path, 'templates')).catch(() => [])).sort();
      if (templates.join() !== 'character.md,item.md,lore.md,place.md') throw new Error(`templates\\: ${templates.join(', ')} (M7b: four sheets)`);
      await page.waitForTimeout(1500);
      const now = await readFile(tokioScene, 'utf8');
      if (now !== saved) throw new Error(`the scene changed:\n${JSON.stringify(saved)}\n→ ${JSON.stringify(now)}`);
      if (await page.locator('[data-testid="toast"][data-kind="error"]').count()) throw new Error('an error toast');
      await page.screenshot({ path: join(OUT, 'smoke-codex.png') });
      return `Enter → file + 2 marks in ${ms} ms; templates\\ ${templates.join(', ')}`;
    });

    await step('P1.5-margin #22: the margin notes: synopsis-leader and codex-leader, the card at its line\'s middle − 12 (smoke-notes.png)', async () => {
      const width = await page.evaluate(() => innerWidth);
      if (width < 1181) throw new Error(`the window is ${width} px wide: the margin (and its notes) needs ≥ 1,181 px`);
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+End');
      for (let i = 0; i < 8; i++) {
        await page.keyboard.press('Enter');
        await page.keyboard.type('The tide came in over the flat stones.', { delay: 4 });
      }
      await page.keyboard.press('Enter');
      await page.keyboard.type('Tokio slept.', { delay: 10 });
      await page.keyboard.press('Home');
      await page.mouse.move(2, 2);
      const card = page.locator('[data-testid="codex-card"]');
      await poll(async () => (await card.isVisible()) && (await card.getAttribute('data-source')) === 'caret', { what: 'the card on the caret line' });
      await page.waitForTimeout(600);
      const g = await page.evaluate(() => {
        const box = (el) => (el ? el.getBoundingClientRect() : null);
        const marks = [...document.querySelectorAll('[data-testid="editor-host"] .cm-codex-mention')];
        const mark = marks[marks.length - 1];
        const m = mark.getClientRects()[0];
        const c = document.querySelector('[data-testid="codex-card"]');
        const leader = (kind) => {
          const p = document.querySelector(`[data-testid="margin-leaders"] [data-testid="${kind}-leader"]`);
          if (!p) return null;
          const ctm = p.getScreenCTM();
          const pt = (d) => {
            const q = p.getPointAtLength(d);
            return { x: q.x * ctm.a + q.y * ctm.c + ctm.e, y: q.x * ctm.b + q.y * ctm.d + ctm.f };
          };
          return { start: pt(0), end: pt(p.getTotalLength()), dots: document.querySelectorAll(`[data-testid="${kind}-leader-dot"]`).length };
        };
        return {
          middle: (m.top + m.bottom) / 2,
          markText: mark.textContent,
          markEntry: mark.getAttribute('data-entry-id'),
          card: box(c),
          cardEntry: c.getAttribute('data-entry-id'),
          synopsis: box(document.querySelector('[data-testid="synopsis-note"]')),
          leaders: { synopsis: document.querySelectorAll('[data-testid="synopsis-leader"]').length, codex: document.querySelectorAll('[data-testid="codex-leader"]').length },
          codexLeader: leader('codex'),
          synopsisLeader: leader('synopsis'),
        };
      });
      await page.screenshot({ path: join(OUT, 'smoke-notes.png') });
      if (g.markText !== 'Tokio') throw new Error(`the last mark is ${JSON.stringify(g.markText)}`);
      if (g.cardEntry !== g.markEntry) throw new Error(`the card shows ${g.cardEntry}, the line mentions ${g.markEntry}`);
      if (g.leaders.synopsis !== 1 || g.leaders.codex !== 1) throw new Error(`leaders: ${JSON.stringify(g.leaders)}`);
      if (!g.synopsisLeader?.dots || !g.codexLeader?.dots) throw new Error('a leader without its dot');
      if (!g.synopsis) throw new Error('no synopsis note');
      const want = g.middle - 12;
      if (Math.abs(g.card.top - want) > 4) throw new Error(`card top ${g.card.top.toFixed(1)}, line middle − 12 = ${want.toFixed(1)} (synopsis note ends at ${g.synopsis.bottom.toFixed(1)})`);
      if (Math.abs(g.codexLeader.start.y - g.middle) > 4) throw new Error(`the codex leader starts at y ${g.codexLeader.start.y.toFixed(1)}, the line's middle is ${g.middle.toFixed(1)}`);
      if (Math.abs(g.codexLeader.end.y - (g.card.top + 9)) > 4) throw new Error(`the codex leader ends at y ${g.codexLeader.end.y.toFixed(1)}, the card's header at ${(g.card.top + 9).toFixed(1)}`);
      return `card top ${g.card.top.toFixed(1)} vs line middle − 12 ${want.toFixed(1)}; leaders: synopsis + codex`;
    });

    let boldScene;
    await step('M5a #24: compile to md, html, docx, epub and pdf through raw IPC: size, magic bytes, ≥ 2 PDF pages', async () => {
      const outDir = join(dirname(project.path), 'out');
      await mkdir(outDir, { recursive: true });
      const cfg = await invoke('compile_config', {});
      if (cfg.presets.length !== 5) throw new Error(`compile_config has ${cfg.presets.length} presets`);
      const ext = { md: 'md', html: 'html', docx: 'docx', epub: 'epub', pdf: 'pdf' };
      const parts = [];
      for (const f of ['md', 'html', 'docx', 'epub', 'pdf']) {
        const preset = cfg.presets.find((p) => p.format === f);
        const path = join(outDir, `smoke.${ext[f]}`);
        const r = await invoke('compile', { preset, path });
        const bytes = await readFile(path);
        if (r.path !== path || r.format !== f) throw new Error(`${f}: result ${JSON.stringify(r)}`);
        if (bytes.length !== r.bytes) throw new Error(`${f}: the file has ${bytes.length} B, the result says ${r.bytes}`);
        const min = f === 'md' ? 200 : 2048;
        if (bytes.length <= min) throw new Error(`${f}: ${bytes.length} B is not above ${min}`);
        const head = bytes.subarray(0, 100).toString('latin1');
        if (f === 'md' && !bytes.toString('utf8').trimStart().startsWith('#')) throw new Error('md: does not start with a heading');
        if (f === 'html' && !/^﻿?<!doctype html/i.test(bytes.toString('utf8', 0, 64))) throw new Error(`html: starts with ${JSON.stringify(head.slice(0, 40))}`);
        if (f === 'docx' && (head.slice(0, 2) !== 'PK' || !bytes.includes(Buffer.from('word/document.xml')))) throw new Error('docx: not a zip with word/document.xml');
        if (f === 'epub' && (head.slice(0, 2) !== 'PK' || !head.includes('mimetype') || !head.includes('application/epub+zip'))) throw new Error(`epub: mimetype entry missing in ${JSON.stringify(head)}`);
        let pages = '';
        if (f === 'pdf') {
          if (!head.startsWith('%PDF-')) throw new Error(`pdf: starts with ${JSON.stringify(head.slice(0, 8))}`);
          const counted = (bytes.toString('latin1').match(/\/Type\s*\/Page(?![s\w])/g) ?? []).length;
          if (Math.max(counted, r.pages ?? 0) < 2) throw new Error(`pdf: ${counted} page objects, result.pages ${r.pages}`);
          pages = `, ${counted} page objects / pages ${r.pages}`;
        }
        parts.push(`${f} ${bytes.length} B${pages}`);
      }
      return parts.join('; ');
    });

    await step('M5a #23: the command refuses a target inside the project (manuscript/, a `..` detour, templates/): invalid, nothing written', async () => {
      const cfg = await invoke('compile_config', {});
      const preset = cfg.presets.find((p) => p.format === 'md');
      const before = new Set(await mdFiles(join(project.path, 'manuscript')));
      const out = [];
      for (const parts of [['manuscript', 'smoke-out.md'], ['nowhere', '..', 'manuscript', 'smoke-dots.md'], ['templates', 'smoke-out.md']]) {
        const path = [project.path, ...parts].join(sep);
        const { err } = await page.evaluate(
          ([a]) => window.__TAURI_INTERNALS__.invoke('compile', a).then((ok) => ({ ok }), (e) => ({ err: e })),
          [{ preset, path }],
        );
        if (err?.kind !== 'invalid') throw new Error(`${parts.join('/')}: expected invalid, got ${JSON.stringify(err)}`);
        expectedIpcErrors.push({ cmd: 'compile', kind: 'invalid' });
        if (await exists(resolve(path))) throw new Error(`${parts.join('/')}: a file was written`);
        out.push(`${parts.join('/')} → invalid`);
      }
      const after = await mdFiles(join(project.path, 'manuscript'));
      if (after.some((f) => !before.has(f))) throw new Error(`new files in manuscript/: ${after.filter((f) => !before.has(f))}`);
      return out.join('; ');
    });

    await step('M5a #24: Ctrl+B on a selected word writes **word** to the .md', async () => {
      const before = new Set(await mdFiles(join(project.path, 'manuscript')));
      await page.locator(UI.newScene).click();
      boldScene = await poll(async () => (await mdFiles(join(project.path, 'manuscript'))).find((f) => !before.has(f)), { what: 'a new .md file' });
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      await page.keyboard.press('Escape');
      await page.locator(UI.editor).first().click();
      await page.keyboard.type('smoke boldword end', { delay: 15 });
      await poll(async () => bodyOf(await readFile(boldScene, 'utf8')).replace(/\n$/, '') === 'smoke boldword end', { timeout: 8000, what: 'the typed text on disk' });
      await page.keyboard.press('Home');
      for (let i = 0; i < 6; i++) await page.keyboard.press('ArrowRight');
      for (let i = 0; i < 8; i++) await page.keyboard.press('Shift+ArrowRight');
      const sel = await page.evaluate(() => getSelection().toString());
      if (sel !== 'boldword') throw new Error(`selected ${JSON.stringify(sel)}`);
      await page.keyboard.press('Control+b');
      const text = await poll(async () => {
        const t = await readFile(boldScene, 'utf8');
        return bodyOf(t).includes('**boldword**') ? t : undefined;
      }, { what: '**boldword** on disk' });
      if (bodyOf(text).replace(/\n$/, '') !== 'smoke **boldword** end') throw new Error(`body ${JSON.stringify(bodyOf(text))}`);
      return 'smoke **boldword** end';
    });

    await step('M5a #24: in never mode a Backspace at the bold word\'s edge keeps ** balanced on disk', async () => {
      await page.keyboard.press('Control+Comma');
      await page.locator('[data-testid="settings-sheet"]').waitFor({ timeout: 5000 });
      await page.locator(UI.settingsWriting).scrollIntoViewIfNeeded();
      try {
        await page.locator(UI.marksNever).check();
        await page.keyboard.press('Escape');
        await page.locator('[data-testid="settings-sheet"]').waitFor({ state: 'hidden', timeout: 5000 });
        await page.locator('.cm-editor[data-marks="never"]').waitFor({ timeout: 3000 });
        await page.locator(UI.editor).first().click();
        await page.keyboard.press('End');
        for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowLeft');
        await page.keyboard.press('Backspace');
        const text = await poll(async () => {
          const t = await readFile(boldScene, 'utf8');
          return bodyOf(t).includes('boldwor**') ? t : undefined;
        }, { what: 'the shortened bold word on disk' });
        const body = bodyOf(text).replace(/\n$/, '');
        if (body !== 'smoke **boldwor** end') throw new Error(`body ${JSON.stringify(body)}`);
        return body;
      } finally {
        if (!(await page.locator('[data-testid="settings-sheet"]').isVisible())) await page.keyboard.press('Control+Comma');
        await page.locator(UI.settingsWriting).scrollIntoViewIfNeeded();
        await page.locator(UI.marksActive).check();
        await page.keyboard.press('Escape');
        await page.locator('[data-testid="settings-sheet"]').waitFor({ state: 'hidden', timeout: 5000 });
      }
    });

    await step('M5a #24: the row menu\'s include flag writes exactly one `compile: false` line', async () => {
      const base = boldScene.split(/[\\/]/).pop();
      const before = await readFile(boldScene, 'utf8');
      const row = page.locator(UI.row(base));
      await row.hover();
      await row.locator(UI.rowMenu).click();
      await page.locator(UI.menuCompile).click();
      const after = await poll(async () => {
        const t = await readFile(boldScene, 'utf8');
        return /^compile: false\r?$/m.test(t) ? t : undefined;
      }, { what: 'compile: false in the frontmatter' });
      const d = diffLines(before, after);
      if (d.added.join() !== 'compile: false' || d.removed.length) throw new Error(`+${JSON.stringify(d.added)} -${JSON.stringify(d.removed)}`);
      if (bodyOf(after) !== bodyOf(before)) throw new Error('the body changed');
      await poll(async () => ((await row.getAttribute('data-compile')) === 'false' ? true : undefined), { what: 'the row\'s data-compile="false"' });
      return 'compile: false added';
    });

    await step('M5a #24: the Compile sheet opens (smoke-compile.png)', async () => {
      await page.locator(UI.compileOpen).click();
      await page.locator(UI.compileSheet).waitFor({ timeout: 5000 });
      await page.waitForTimeout(500);
      await page.screenshot({ path: join(OUT, 'smoke-compile.png') });
      await page.keyboard.press('Escape');
      await page.locator(UI.compileSheet).waitFor({ state: 'hidden', timeout: 5000 });
    });

    await step('M4 #2: trash and restore of an entry move its file (raw IPC)', async () => {
      const entries = await invoke('codex_list', {});
      const tokio = entries.find((e) => e.title === 'Tokio');
      if (!tokio) throw new Error(`no Tokio in codex_list: ${JSON.stringify(entries.map((e) => e.title))}`);
      const live = join(project.path, 'codex', 'characters', 'Tokio.md');
      const trashed = join(project.path, 'trash', 'Tokio.md');
      const tree = await invoke('node_trash', { id: tokio.id });
      const t = tree.trash.find((n) => n.id === tokio.id);
      if (t?.trashed_from !== 'codex-character') throw new Error(`trashed_from ${t?.trashed_from}`);
      await poll(async () => (await exists(trashed)) && !(await exists(live)), { what: 'Tokio.md in trash\\' });
      await invoke('node_restore', { id: tokio.id });
      await poll(async () => (await exists(live)) && !(await exists(trashed)), { what: 'Tokio.md back in codex\\characters\\' });
      if (await exists(join(project.path, 'codex', 'characters', '_folder.yaml'))) throw new Error('a _folder.yaml under codex\\');
      return `${tokio.id}: trash\\Tokio.md and back`;
    });

    await step('M4 #21: starring two names writes .kalem\\names-shortlist.yaml (two lines); a reopen lists them (smoke-names.png)', async () => {
      await reloadInto(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      await openNamesView();
      await poll(async () => (await page.locator(UI.nameRow).count()) === 20, { what: '20 name rows' });
      const picked = [];
      for (const i of [0, 2]) {
        const row = page.locator(UI.nameRow).nth(i);
        picked.push(await row.getAttribute('data-display'));
        await row.locator(UI.nameStar).click();
      }
      const shortlist = join(project.path, '.kalem', 'names-shortlist.yaml');
      const text = await poll(async () => {
        const t = await readFile(shortlist, 'utf8').catch(() => '');
        return t.replace(/\r/g, '').split('\n').filter(Boolean).length === 2 ? t : undefined;
      }, { what: 'two lines in names-shortlist.yaml' });
      for (const d of picked) if (!text.includes(d)) throw new Error(`${d} is not in the file:\n${text}`);
      await page.screenshot({ path: join(OUT, 'smoke-names.png') });
      await reloadInto(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      await openNamesView();
      const listed = await poll(async () => {
        const rows = await page.locator(UI.shortlistRow).evaluateAll((els) => els.map((e) => e.getAttribute('data-display')));
        return rows.length === 2 ? rows : undefined;
      }, { what: 'the two shortlisted names after a reopen' });
      if (JSON.stringify(listed) !== JSON.stringify(picked)) throw new Error(`listed ${JSON.stringify(listed)}, starred ${JSON.stringify(picked)}`);
      await page.keyboard.press('Control+1');
      return picked.join(' + ');
    });

    let imgScene;
    let imgAsset;
    let lanternsPng;
    const needFixtures = async (what) => {
      if (!FIXTURES) throw new Error(`KALEM_SMOKE_FIXTURES is not set (${what}): run the smoke through e2e/real/run-smoke.sh, which copies the fixtures to the runner folder`);
    };

    await step('M5b #30: paste an image into a scene (smoke-image.png)', async () => {
      await needFixtures('images');
      lanternsPng = await readFile(join(FIXTURES, 'images', 'lanterns-1600x900.png')).catch(() => {
        throw new Error(`missing fixture ${join(FIXTURES, 'images', 'lanterns-1600x900.png')} (run-smoke.sh copies e2e/fixtures/images)`);
      });
      const root = (await invoke('binder_tree', {})).manuscript.id;
      const a = await invoke('node_create', { parent: root, kind: 'folder', title: 'Pictures' });
      const b = await invoke('node_create', { parent: a.id, kind: 'folder', title: 'Harbour' });
      await invoke('node_create', { parent: b.id, kind: 'doc', title: 'Image scene' });
      imgScene = join(project.path, 'manuscript', 'Pictures', 'Harbour', 'Image scene.md');
      await poll(() => exists(imgScene), { what: imgScene });
      await reloadInto(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      await openRow('Image scene.md');
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      await page.locator(UI.editor).first().click();
      await page.keyboard.type('Before the lanterns.', { delay: 15 });
      await poll(async () => (await readFile(imgScene, 'utf8')).includes('Before the lanterns.'), { timeout: 8000, what: 'the typed text on disk' });
      await page.evaluate(([b64]) => {
        const bin = atob(b64);
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
        const dt = new DataTransfer();
        dt.items.add(new File([bytes], 'lanterns.png', { type: 'image/png' }));
        document.querySelector('[data-testid="editor-host"] .cm-content').dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
      }, [lanternsPng.toString('base64')]);
      imgAsset = await poll(async () => (await readdir(join(project.path, '_assets'))).find((f) => /^lanterns-[0-9a-f]{12}\.png$/.test(f)), { what: '_assets\\lanterns-<hash12>.png' });
      const stored = await readFile(join(project.path, '_assets', imgAsset));
      if (Buffer.compare(stored, lanternsPng) !== 0) throw new Error(`${imgAsset} (${stored.length} B) is not byte-identical to the fixture (${lanternsPng.length} B)`);
      const depth = relative(project.path, dirname(imgScene)).split(sep).length;
      const ref = `![](${'../'.repeat(depth)}_assets/${imgAsset})`;
      await poll(async () => (await readFile(imgScene, 'utf8')).replace(/\r/g, '').includes(ref), { timeout: 8000, what: `${ref} in the .md` });
      const img = page.locator(UI.imageImg).first();
      await img.waitFor({ timeout: 8000 });
      const shown = await poll(async () => {
        const r = await img.evaluate((el) => ({ w: el.naturalWidth, src: el.currentSrc || el.src }));
        return r.w ? r : undefined;
      }, { what: 'the image drawn' });
      if (shown.w !== 1600) throw new Error(`naturalWidth ${shown.w}`);
      if (!shown.src.startsWith('http://kalem-asset.localhost/')) throw new Error(`src ${shown.src}`);
      await page.keyboard.press('Escape');
      await page.screenshot({ path: join(OUT, 'smoke-image.png') });
      return `${imgAsset} (${stored.length} B), ${ref}`;
    });

    await step('M5b #4: the scheme serves only project images', async () => {
      const mark = issues.length;
      const base = 'http://kalem-asset.localhost/';
      const outsideName = 'kalem-smoke-outside.png';
      const outside = join(dirname(project.path), outsideName);
      const dotImg = join(project.path, '.kalem', 'smoke-dot.png');
      await writeFile(outside, lanternsPng);
      await writeFile(dotImg, lanternsPng);
      try {
        const good = await loadImage(`${base}_assets%2F${imgAsset}`);
        if (!good.ok || good.width !== 1600) throw new Error(`the project image: ${JSON.stringify(good)}`);
        const refused = [
          `..%2F${outsideName}`,
          `%2E%2E%2F${outsideName}`,
          `..%5C${outsideName}`,
          `_assets%2F..%2F..%2F${outsideName}`,
          `.kalem%2Fsmoke-dot.png`,
          encodeURIComponent(outside),
        ];
        for (const r of refused) {
          const got = await loadImage(`${base}${r}`);
          if (got.ok) throw new Error(`${decodeURIComponent(r)} was served (${got.width} px)`);
        }
        await page.waitForTimeout(300);
        const kept = issues.slice(mark).filter((i) => !(i.type === 'console.error' && /Failed to load resource/.test(i.text)));
        issues.splice(mark, issues.length - mark, ...kept);
        return `served ${imgAsset}; refused ${refused.map((r) => decodeURIComponent(r)).join(', ')} (all decodable PNGs)`;
      } finally {
        await rm(outside, { force: true });
        await rm(dotImg, { force: true });
      }
    });

    await step('M5b #12: compile with the image to md, html, docx, epub and pdf', async () => {
      const outDir = join(dirname(project.path), 'out-images');
      await mkdir(outDir, { recursive: true });
      const cfg = await invoke('compile_config', {});
      const run = async (f) => {
        const path = join(outDir, `smoke-img.${f}`);
        const r = await invoke('compile', { preset: cfg.presets.find((p) => p.format === f), path });
        if (r.warnings.some((w) => w.kind === 'images_skipped')) throw new Error(`${f}: images_skipped ${JSON.stringify(r.warnings)}`);
        return { r, bytes: await readFile(path) };
      };
      const parts = [];
      const md = await run('md');
      const copy = join(outDir, 'smoke-img-images', imgAsset);
      if (!(await exists(copy)) || Buffer.compare(await readFile(copy), lanternsPng) !== 0) throw new Error(`md: ${copy} is missing or differs from the fixture`);
      if (!md.bytes.toString('utf8').includes(`smoke-img-images/${imgAsset}`)) throw new Error('md: the text does not reference the copied image');
      if (md.r.files < 2) throw new Error(`md: files ${md.r.files}`);
      parts.push(`md + ${md.r.files - 1} image`);
      const html = await run('html');
      if (!html.bytes.toString('utf8').includes('data:image/png;base64,')) throw new Error('html: no data:image/png;base64,');
      parts.push('html data URI');
      const docx = await run('docx');
      if (![...zipEntries(docx.bytes).keys()].some((k) => k.startsWith('word/media/'))) throw new Error('docx: no entry under word/media/');
      parts.push('docx word/media');
      const epub = await run('epub');
      const entries = zipEntries(epub.bytes);
      if (!entries.has(`OEBPS/images/${imgAsset}`)) throw new Error(`epub: no OEBPS/images/${imgAsset} in ${[...entries.keys()].join(', ')}`);
      const opf = [...entries.keys()].find((k) => k.endsWith('content.opf'));
      const manifest = zipRead(epub.bytes, entries, opf).toString('utf8');
      const item = [...manifest.matchAll(/<item\b[^>]*>/g)].map((m) => m[0]).find((i) => i.includes(imgAsset));
      if (!item || !/media-type="image\/png"/.test(item)) throw new Error(`epub: no image/png manifest item for ${imgAsset}: ${item}`);
      parts.push('epub images/ + manifest');
      const pdf = await run('pdf');
      if (!/\/Subtype\s*\/Image/.test(pdf.bytes.toString('latin1'))) throw new Error('pdf: no /Subtype /Image');
      parts.push('pdf /Subtype /Image');
      await rm(outDir, { recursive: true, force: true }).catch(() => {});
      return parts.join('; ');
    });

    await step('M5b #22: import both Scrivener flavours and the Markdown folder (raw IPC): outline, report, the source untouched', async () => {
      await needFixtures('import sources');
      const outline = JSON.parse(await readFile(join(FIXTURES, 'import.json'), 'utf8').catch(() => {
        throw new Error(`missing ${join(FIXTURES, 'import.json')} (run-smoke.sh copies src-tauri/tests/fixtures/contract/import.json)`);
      }));
      const sources = [
        ['scrivener', 'scriv-mac', 'Bintang.scriv', outline.scrivener],
        ['scrivener', 'scriv-win', 'Bintang.scriv', outline.scrivener],
        ['markdown', 'md-folder', 'Hujan', outline.markdown],
      ];
      const missing = [];
      for (const [, dir, name] of sources) if (!(await exists(join(FIXTURES, 'import', dir, name)))) missing.push(`import\\${dir}\\${name}`);
      if (missing.length) throw new Error(`import fixtures missing in ${FIXTURES}: ${missing.join(', ')} (src-tauri/tests/fixtures/import/{scriv-mac,scriv-win,md-folder} must exist and run-smoke.sh must copy them)`);
      const scratch = join(dirname(project.path), `kalem-smoke-import-${Date.now()}`);
      const parts = [];
      try {
        for (const [i, [kind, dir, name, want]] of sources.entries()) {
          const src = join(FIXTURES, 'import', dir, name);
          const before = await fingerprint(src);
          const dest = join(scratch, `imported-${i + 1}`);
          const r = await invoke('import_project', { kind, source: src, dest, lang: 'en' });
          const problems = outlineProblems(r.snapshot.tree, want);
          if (problems.length) throw new Error(`${dir}: the binder differs from import.json:\n  ${problems.join('\n  ')}`);
          const w = want.report;
          for (const k of ['docs', 'folders', 'images', 'trashed', 'research_files']) {
            if (r.report[k] !== w[k]) throw new Error(`${dir}: report.${k} ${r.report[k]}, import.json ${w[k]}`);
          }
          const kinds = [...new Set(r.report.issues.map((x) => x.kind))].sort();
          if (JSON.stringify(kinds) !== JSON.stringify([...w.issue_kinds].sort())) throw new Error(`${dir}: issue kinds ${kinds}, import.json ${w.issue_kinds}`);
          if (r.report.saved_to !== '.kalem/import-report.md') throw new Error(`${dir}: saved_to ${r.report.saved_to}`);
          const reportText = await readFile(join(dest, '.kalem', 'import-report.md'), 'utf8').catch(() => null);
          if (!reportText) throw new Error(`${dir}: .kalem\\import-report.md was not written`);
          const after = await fingerprint(src);
          if (JSON.stringify(after) !== JSON.stringify(before)) {
            const changed = Object.keys({ ...before, ...after }).filter((k) => before[k] !== after[k]);
            throw new Error(`${dir}: the source changed: ${changed.slice(0, 5).join(', ')}`);
          }
          parts.push(`${dir}: ${r.report.docs} docs, ${r.report.folders} folders, ${Object.keys(before).length} source files untouched`);
          await invoke('project_close', {});
        }
      } finally {
        await invoke('project_close', {}).catch(() => {});
        await rm(scratch, { recursive: true, force: true }).catch(() => {});
      }
      await invoke('project_open', { path: project.path });
      await reloadInto(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      return parts.join('; ');
    });

    await step('M5b #14: Empty trash through the UI: the file is gone and History holds it (smoke-trash-confirm.png)', async () => {
      const before = new Set(await mdFiles(join(project.path, 'manuscript')));
      await page.locator(UI.newScene).click();
      const doomed = await poll(async () => (await mdFiles(join(project.path, 'manuscript'))).find((f) => !before.has(f)), { what: 'a new .md file' });
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      await page.keyboard.press('Escape');
      await page.locator(UI.editor).first().click();
      const line = 'This scene is deleted for good.';
      await page.keyboard.type(line, { delay: 15 });
      await poll(async () => (await readFile(doomed, 'utf8')).includes(line), { timeout: 8000, what: 'the typed text on disk' });
      const base = basename(doomed);
      const row = page.locator(UI.row(base));
      await row.hover();
      await row.locator(UI.rowMenu).click();
      await page.locator(UI.menuTrash).click();
      const trashed = join(project.path, 'trash', base);
      await poll(async () => (await exists(trashed)) && !(await exists(doomed)), { what: `${base} in trash\\` });
      await page.locator(UI.trashEmpty).scrollIntoViewIfNeeded();
      await page.locator(UI.trashEmpty).click();
      await page.locator(UI.confirmSheet).waitFor({ timeout: 5000 });
      await page.waitForTimeout(500);
      await page.screenshot({ path: join(OUT, 'smoke-trash-confirm.png') });
      await page.locator(UI.confirmOk).click();
      await poll(async () => !(await exists(trashed)), { what: `${base} gone from trash\\` });
      const gitDir = join(project.path, '.git');
      const found = await poll(async () => {
        let oid = await gitHead(gitDir);
        for (let i = 0; i < 16 && oid; i++) {
          const commit = (await gitObject(gitDir, oid)).body.toString('utf8');
          if (/^Kalem-Reason: before_delete$/m.test(commit)) return { oid, commit };
          oid = /^parent ([0-9a-f]{40})$/m.exec(commit)?.[1];
        }
      }, { what: 'a before_delete checkpoint in the history store' });
      const kept = await gitFileAt(gitDir, found.commit, `trash/${base}`);
      if (!kept?.includes(line)) throw new Error(`trash/${base} in the before_delete checkpoint lacks the text:\n${kept}`);
      return `${found.oid.slice(0, 7)}… holds trash/${base}`;
    });

    await step('keystroke latency on a 60 KB scene (WebView2)', async () => {
      const unit = '*Kai* **menulis** [surat](https://x.y "s") untuk Tokio. The lantern swung over the ~~black~~ water. ';
      let big = '';
      for (let i = 0; big.length < 60_000; i++) big += unit + (i % 10 === 9 ? (i % 40 === 39 ? '\n\n* * *\n\n' : '\n\n') : '');
      await page.locator(UI.row(basename(file))).click();
      const text = await readFile(file, 'utf8');
      await poll(async () => !(await page.locator(UI.editor).first().innerText()).includes('Written on the laptop'), {
        what: 'the first scene in the editor',
      });
      await page.waitForTimeout(300);
      await writeFile(file, text.slice(0, text.indexOf('\n---\n', 4) + 5) + big);
      await poll(async () => (await page.locator(UI.editor).first().innerText()).includes('black water'), {
        timeout: 8000,
        what: 'the 60 KB body in the editor',
      });
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+End');
      for (let i = 0; i < 4; i++) await page.keyboard.press('PageUp');
      const live = await page.evaluate(() => {
        const lines = [...document.querySelectorAll('[data-testid="editor-host"] .cm-line:not(.cm-activeLine)')];
        return {
          leaked: lines.filter((l) => /\*\*|\]\(/.test(l.textContent ?? '')).length,
          lines: lines.length,
          breaks: document.querySelectorAll('.cm-scene-break').length,
        };
      });
      if (live.leaked || live.lines < 5 || !live.breaks) throw new Error(`live styling not active on the 60 KB scene: ${JSON.stringify(live)}`);
      const marks = await page.locator(UI.mark).count();
      if (marks < 10) throw new Error(`only ${marks} Codex marks in the 60 KB scene's visible lines`);
      await page.evaluate(() => {
        const samples = [];
        const ch = new MessageChannel();
        ch.port1.onmessage = (e) => samples.push(performance.now() - e.data);
        const onKey = () => {
          const t0 = performance.now();
          requestAnimationFrame(() => ch.port2.postMessage(t0));
        };
        addEventListener('keydown', onKey, true);
        window.__smokeProbe = { samples, stop: () => removeEventListener('keydown', onKey, true) };
      });
      await page.keyboard.type('warm up ', { delay: 25 });
      await page.evaluate(() => window.__smokeProbe.samples.splice(0));
      await page.keyboard.type('Kai **menulis** surat. The *lantern* swung. '.repeat(6).slice(0, 200), { delay: 25 });
      await page.waitForTimeout(200);
      const samples = await page.evaluate(() => (window.__smokeProbe.stop(), window.__smokeProbe.samples));
      const sorted = [...samples].sort((a, b) => a - b);
      const at = (p) => sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1))];
      const [p50, p95, max] = [at(50), at(95), sorted.at(-1)].map((v) => v.toFixed(1));
      if (samples.length < 180 || at(95) >= 33.4) throw new Error(`n=${samples.length} p50 ${p50} p95 ${p95} max ${max} ms`);
      return `n=${samples.length}: p50 ${p50} ms, p95 ${p95} ms, max ${max} ms`;
    });

    const builtin = async (id) => {
      const read = async (name) => JSON.parse((await readFile(join(FIXTURES, 'themes', `${name}.json`), 'utf8')).replace(/^﻿/, ''));
      const raw = await read(id);
      const base = await read(raw.base === 'light' ? 'utsuwa-light' : 'utsuwa-dark');
      return { ...raw, tokens: { ...base.tokens, ...raw.tokens } };
    };
    const rgba = (css) =>
      page.evaluate((c) => {
        const cv = document.createElement('canvas');
        cv.width = cv.height = 1;
        const ctx = cv.getContext('2d', { willReadFrequently: true });
        ctx.clearRect(0, 0, 1, 1);
        ctx.fillStyle = '#000';
        ctx.fillStyle = c;
        ctx.fillRect(0, 0, 1, 1);
        const d = ctx.getImageData(0, 0, 1, 1).data;
        return [d[0], d[1], d[2], d[3] / 255];
      }, css);
    const computedColor = (css) =>
      page.evaluate((v) => {
        const probe = document.createElement('span');
        probe.style.color = v;
        document.body.append(probe);
        const out = getComputedStyle(probe).color;
        probe.remove();
        return out;
      }, css);
    const lum = ([r, g, b]) => {
      const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
      return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
    };
    const ratio = (a, b) => {
      const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
      return (x + 0.05) / (y + 0.05);
    };
    const htmlAttr = (name) => page.evaluate((n) => document.documentElement.getAttribute(n), name);
    const htmlStyle = () => page.evaluate(() => document.documentElement.style.cssText);
    const openAppearance = async () => {
      if (!(await page.locator(UI.settingsSheet).isVisible())) {
        await page.keyboard.press('Control+Comma');
        await page.locator(UI.settingsSheet).waitFor({ timeout: 5000 });
      }
      await page.locator(UI.settingsTheme).scrollIntoViewIfNeeded();
    };
    const closeSettings = async () => {
      if (await page.locator(UI.settingsSheet).isVisible()) {
        await page.keyboard.press('Escape');
        await page.locator(UI.settingsSheet).waitFor({ state: 'hidden', timeout: 5000 });
      }
    };
    const chooseCard = async (id) => {
      await openAppearance();
      const follow = page.locator(UI.themeFollow);
      if (await follow.isChecked()) await follow.uncheck();
      await page.locator(UI.themeCard(id)).scrollIntoViewIfNeeded();
      await page.locator(UI.themeCard(id)).click();
      await poll(async () => (await htmlAttr('data-theme-id')) === id, { what: `<html data-theme-id="${id}">` });
    };
    const vibrancyCalls = async () => (await ipcLog()).filter((e) => e.type === 'invoke' && e.cmd === 'window_vibrancy_set');
    const windowRect = () =>
      page.evaluate(() => ({ x: Math.round(screenX * devicePixelRatio), y: Math.round(screenY * devicePixelRatio), w: Math.round(outerWidth * devicePixelRatio), h: Math.round(outerHeight * devicePixelRatio) }));
    const captureWindow = async (out) => {
      const r = await windowRect();
      const png = join(tmpdir(), `kalem-smoke-desktop-${Date.now()}.png`);
      const ps =
        `Add-Type -AssemblyName System.Drawing; Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public static class Dpi { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'; [Dpi]::SetProcessDPIAware() | Out-Null; ` +
        `$b = New-Object System.Drawing.Bitmap ${r.w}, ${r.h}; $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(${r.x}, ${r.y}, 0, 0, $b.Size); ` +
        `$o = @(); for ($i = 0; $i -lt 9; $i++) { for ($j = 0; $j -lt 9; $j++) { $p = $b.GetPixel([int](${r.w} * (0.25 + 0.5 * $i / 8)), [int](${r.h} * (0.25 + 0.5 * $j / 8))); $o += "$($p.R),$($p.G),$($p.B),$($p.A)" } }; ` +
        `$b.Save('${png.replace(/'/g, "''")}', [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $b.Dispose(); $o -join ';'`;
      const text = execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', ps], { encoding: 'utf8' }).trim();
      await writeFile(out, await readFile(png));
      await rm(png, { force: true });
      return { rect: r, samples: text.split(';').map((t) => t.split(',').map(Number)) };
    };
    const captureBehindPage = async (out) => {
      const tag = await page.addStyleTag({ content: 'html,body{background:transparent!important}html{color-scheme:light!important}body{visibility:hidden!important}' });
      try {
        await page.waitForTimeout(500);
        return await captureWindow(out);
      } finally {
        await tag.evaluate((el) => el.remove()).catch(() => {});
        await page.waitForTimeout(200);
      }
    };
    const OPAQUE_BG = [15, 12, 10];
    const dist = (a, b) => Math.max(...a.map((v, i) => Math.abs(v - b[i])));
    const blankCapture = (samples) =>
      samples.length !== 81 || samples.some((p) => p.length !== 4 || p.some(Number.isNaN) || p[3] !== 255) || samples.every((p) => dist(p, samples[0]) <= 2);
    const windowOnScreen = async (out) => {
      const id = await page.evaluate(() => {
        const d = document.createElement('div');
        d.id = 'smoke-capture-marker';
        d.style.cssText = 'position:fixed;inset:0;background:rgb(255,0,255);z-index:2147483647';
        document.body.append(d);
        return d.id;
      });
      try {
        await page.waitForTimeout(300);
        const c = await captureWindow(out);
        return c.samples.filter((p) => p.length === 4 && dist(p.slice(0, 3), [255, 0, 255]) <= 8).length >= 73;
      } finally {
        await page.evaluate((x) => document.getElementById(x)?.remove(), id).catch(() => {});
        await page.waitForTimeout(200);
      }
    };
    let glassBehind = null;
    let captureWorks = false;
    const theme = { dir: '', start: { follow: true, id: 'utsuwa-dark' }, files: [], startRead: false };
    const smokeFiles = async () => {
      const out = [];
      for (const d of [theme.dir, join(theme.dir, 'removed')]) {
        const names = await readdir(d).catch(() => []);
        for (const n of names) if (/^smoke-/.test(n)) out.push(join(d, n));
      }
      return out;
    };
    const cleanupThemes = async () => {
      themeCleanup = null;
      for (const f of [...theme.files, ...(await smokeFiles())]) await rm(f, { force: true });
      if (!theme.startRead || closed) return 'files removed';
      await closeSettings().catch(() => {});
      await openAppearance();
      if (theme.start.follow) await page.locator(UI.themeFollow).check();
      else await chooseCard(theme.start.id);
      await closeSettings();
      return theme.start.follow ? 'files removed, following the system again' : `files removed, back on ${theme.start.id}`;
    };
    const themeFile = (id, base, extra = {}) => ({
      kalem_theme: 1,
      id,
      name: { en: id, id },
      base,
      author: 'smoke',
      tokens: {
        bg: '#101a14', 'bg-rail': '#0c140f', 'bg-drawer': '#14201a', 'bg-raise': '#1a2820', 'bg-hover': '#22332a', line: '#33463b', 'line-soft': '#283a30',
        ink: '#e6eddf', 'ink-2': '#bfcab7', 'ink-3': '#9eae9a', 'ink-dim': '#8fa08b', akari: '#e8b25a', shu: '#e0795f', kaki: '#e0a070', koke: '#9fc78a',
        ai: '#8ab0d8', fuji: '#b79ad4', kuchiba: '#cfc16f', nezumi: '#9aa08f',
      },
      ...extra,
    });

    await step('P2 #20: themes_list (raw IPC) answers with the dev profile\'s themes folder', async () => {
      const listing = await invoke('themes_list', {});
      if (typeof listing.dir !== 'string' || !/profiles[\\/]dev[\\/]themes$/i.test(listing.dir.replace(/\//g, '\\'))) throw new Error(`dir ${listing.dir}`);
      if (!Array.isArray(listing.files)) throw new Error(`files: ${JSON.stringify(listing.files)}`);
      theme.dir = listing.dir;
      themeCleanup = cleanupThemes;
      const stale = await smokeFiles();
      for (const f of stale) await rm(f, { force: true });
      const note = stale.length ? `; removed ${stale.length} leftover(s) of an earlier smoke: ${stale.map((f) => relative(theme.dir, f)).join(', ')}` : '';
      return `${listing.dir}: ${listing.files.length - stale.filter((f) => dirname(f) === theme.dir).length} file(s)${note}`;
    });

    await step('P2 #20: two theme files written into the folder show as cards: Moss usable, the hostile one with notes and nothing unsafe applied', async () => {
      await mkdir(theme.dir, { recursive: true });
      const moss = join(theme.dir, 'smoke-moss.json');
      const hostile = join(theme.dir, 'smoke-hostile.json');
      await writeFile(moss, JSON.stringify(themeFile('smoke-moss', 'dark'), null, 2));
      await writeFile(hostile, JSON.stringify({ kalem_theme: 1, id: 'smoke-hostile', name: 'Smoke hostile', base: 'dark', tokens: { bg: 'url(https://example.invalid/a.png)', ink: 'expression(alert(1))' }, script: 'alert(1)' }));
      theme.files.push(moss, hostile);
      await openAppearance();
      theme.start.follow = await page.locator(UI.themeFollow).isChecked();
      theme.start.id = await htmlAttr('data-theme-id');
      theme.startRead = true;
      await closeSettings();
      await page.keyboard.press('Control+Comma');
      await page.locator(UI.settingsSheet).waitFor({ timeout: 5000 });
      await page.locator(UI.settingsTheme).scrollIntoViewIfNeeded();
      const follow = page.locator(UI.themeFollow);
      if (await follow.isChecked()) await follow.uncheck();
      await page.locator(UI.themeCard('smoke-moss')).waitFor({ timeout: 5000 });
      const state = (id) => page.locator(UI.themeCard(id)).getAttribute('data-state');
      if ((await state('smoke-moss')) !== 'ok') throw new Error(`smoke-moss is "${await state('smoke-moss')}"`);
      if ((await state('smoke-hostile')) !== 'notes') throw new Error(`smoke-hostile is "${await state('smoke-hostile')}", wanted "notes"`);
      await chooseCard('smoke-hostile');
      const style = await htmlStyle();
      if (/url\(|expression/i.test(style)) throw new Error(`hostile values reached <html style>: ${style.slice(0, 300)}`);
      await poll(async () => (await page.locator('[data-testid="toast"][data-kind="error"]').count()) === 0, { timeout: 1500, what: 'no error toast' });
      return `inline style ${style.length} chars, no url( or expression`;
    });

    await step('P2 #20: theme_import (raw IPC) copies a file from %TEMP%; Settings lists it; theme_remove (raw IPC) takes it away', async () => {
      const src = join(tmpdir(), `Smoke Import ${Date.now()}.json`);
      await writeFile(src, JSON.stringify(themeFile('smoke-imported', 'dark')));
      try {
        const copy = await invoke('theme_import', { path: src });
        theme.files.push(join(theme.dir, copy.file));
        if (!/^smoke-import-\d+\.json$/.test(copy.file) || copy.error !== null || !copy.text.includes('smoke-imported')) throw new Error(`theme_import: ${JSON.stringify(copy).slice(0, 200)}`);
        await closeSettings();
        await openAppearance();
        await page.locator(UI.themeCard('smoke-imported')).waitFor({ timeout: 5000 });
        const left = await invoke('theme_remove', { file: copy.file });
        if (left.files.some((f) => f.file === copy.file)) throw new Error('theme_remove left the file listed');
        if (await exists(join(theme.dir, copy.file))) throw new Error('theme_remove left the file in the folder');
        const aside = join(theme.dir, 'removed', copy.file);
        theme.files.push(aside);
        if (!(await readFile(aside, 'utf8').catch(() => '')).includes('smoke-imported')) throw new Error(`theme_remove: no copy at ${aside}`);
        await closeSettings();
        await openAppearance();
        await poll(async () => (await page.locator(UI.themeCard('smoke-imported')).count()) === 0, { what: 'the imported card to go' });
        return `${copy.file} (moved to removed/)`;
      } finally {
        await rm(src, { force: true });
      }
    });

    await step('P2 #20: a live switch to Paper (no reload) and to High contrast (ink/bg >= 7:1); smoke-theme-paper.png, smoke-theme-hc.png', async () => {
      await page.evaluate(() => (window.__marker = 1));
      const paper = await builtin('paper');
      await chooseCard('paper');
      const probe = await computedColor(paper.tokens.bg);
      const bodyBg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
      if (bodyBg !== probe) throw new Error(`body background ${bodyBg}, Paper's bg is ${probe}`);
      await page.waitForTimeout(500);
      await page.screenshot({ path: join(OUT, 'smoke-theme-paper.png') });
      await chooseCard('high-contrast');
      const [ink, bg] = await page.evaluate(() => {
        const cs = (sel, prop) => getComputedStyle(document.querySelector(sel))[prop];
        return [cs('body', 'color'), cs('body', 'backgroundColor')];
      });
      const r = ratio(await rgba(ink), await rgba(bg));
      if (r < 7) throw new Error(`High contrast: ink ${ink} on ${bg} is ${r.toFixed(2)}:1, wanted >= 7`);
      await page.waitForTimeout(500);
      await page.screenshot({ path: join(OUT, 'smoke-theme-hc.png') });
      if ((await page.evaluate(() => window.__marker)) !== 1) throw new Error('the page reloaded while switching (window.__marker is gone)');
      return `ink/bg ${r.toFixed(1)}:1`;
    });

    await step('P2 #20: Glass asks for Mica (Windows 11) and frosts the chrome over an opaque page (smoke-glass.png, smoke-glass-desktop.png)', async () => {
      const win11 = Number(release().split('.')[2]) >= 22000;
      const before = (await vibrancyCalls()).length;
      await chooseCard('glass');
      const call = await poll(async () => (await vibrancyCalls()).slice(before).find((e) => e.args?.effect === 'mica'), { what: 'window_vibrancy_set("mica")' });
      const result = call.result ?? {};
      if (win11 && result.applied !== 'mica') throw new Error(`Windows 11 (build ${release()}): ${JSON.stringify(result)}`);
      if (!win11 && !(result.applied === 'none' && result.reason === 'unsupported')) throw new Error(`Windows 10 (build ${release()}): ${JSON.stringify(result)}`);
      if (!win11) return `build ${release()}: none/unsupported, as expected`;
      await poll(async () => (await htmlAttr('data-glass')) === 'on', { what: '<html data-glass="on">' });
      const facts = await page.evaluate(() => {
        const cs = (sel) => getComputedStyle(document.querySelector(sel));
        return { main: cs('main[data-page]').backgroundColor, bg: getComputedStyle(document.documentElement).getPropertyValue('--bg').trim(), bar: cs('[data-testid="titlebar"]').backdropFilter, body: cs('body').backgroundColor };
      });
      const [m, want, body] = [await rgba(facts.main), await rgba(facts.bg), await rgba(facts.body)];
      if (m[3] !== 1 || m.slice(0, 3).join() !== want.slice(0, 3).join()) throw new Error(`main[data-page] is ${facts.main}, --bg is ${facts.bg}`);
      if (body[3] !== 0) throw new Error(`body is ${facts.body}, wanted transparent`);
      if (!facts.bar.includes('blur(')) throw new Error(`title bar backdrop-filter "${facts.bar}"`);
      await page.waitForTimeout(600);
      await page.screenshot({ path: join(OUT, 'smoke-glass.png') });
      const shot = await captureWindow(join(OUT, 'smoke-glass-desktop.png'));
      glassBehind = await captureBehindPage(join(OUT, 'smoke-glass-behind.png'));
      captureWorks = !blankCapture(shot.samples) && (await windowOnScreen(join(OUT, 'smoke-glass-marker.png')));
      if (!captureWorks)
        return manual(`mica applied (${release()}), but a capture of the window's rectangle doesn't show this window (blank, or another window covers it: smoke-glass-marker.png): check by eye that Mica shows through the title bar`);
      const far = glassBehind.samples.filter((p) => dist(p.slice(0, 3), OPAQUE_BG) > 6).length;
      if (far < 41) throw new Error(`behind the page the window is the webview's opaque ground (${far}/81 samples differ from rgb(${OPAQUE_BG})): Mica doesn't show through (smoke-glass-behind.png)`);
      return `mica applied and showing (${far}/81 samples behind the page differ from the opaque ground); window ${shot.rect.w}x${shot.rect.h} at ${shot.rect.x},${shot.rect.y}`;
    });

    await step('P2 #20: back to Utsuwa Dark: the material is cleared, data-glass is gone, the body is opaque', async () => {
      const before = (await vibrancyCalls()).length;
      await chooseCard('utsuwa-dark');
      const call = await poll(async () => (await vibrancyCalls()).slice(before).find((e) => e.args?.effect === 'none'), { what: 'window_vibrancy_set("none")' });
      if (call.result?.applied !== 'none') throw new Error(JSON.stringify(call.result));
      if ((await htmlAttr('data-glass')) !== null) throw new Error(`data-glass="${await htmlAttr('data-glass')}" is still on <html>`);
      const body = await rgba(await page.evaluate(() => getComputedStyle(document.body).backgroundColor));
      if (body[3] !== 1) throw new Error(`body background alpha ${body[3]}`);
      if (!glassBehind) return 'no Glass capture to compare (Windows 10)';
      if (!captureWorks || !(await windowOnScreen(join(OUT, 'smoke-dark-marker.png'))))
        return manual("a capture of the window's rectangle doesn't show this window (blank, or another window covers it: smoke-dark-marker.png): check by eye that the window is solid again");
      const behind = await captureBehindPage(join(OUT, 'smoke-dark-behind.png'));
      const off = behind.samples.filter((p) => p[3] !== 255 || dist(p.slice(0, 3), OPAQUE_BG) > 3).length;
      if (off > 0) throw new Error(`behind the page ${off}/81 samples aren't the opaque ground rgb(${OPAQUE_BG}): the webview stayed transparent (smoke-dark-behind.png)`);
      return 'opaque again: behind the page is the webview\'s own ground';
    });

    await step('P2 #20: High contrast chosen, a reload starts in it at the first frame', async () => {
      await chooseCard('high-contrast');
      const hc = await builtin('high-contrast');
      await page.addInitScript(() => {
        requestAnimationFrame(() => {
          const h = document.documentElement;
          window.__firstFrame = { id: h.getAttribute('data-theme-id'), base: h.getAttribute('data-theme'), bg: getComputedStyle(h).backgroundColor };
        });
      });
      await page.reload({ waitUntil: 'load' });
      const first = await poll(() => page.evaluate(() => window.__firstFrame), { what: 'the first-frame record' });
      const want = await computedColor(hc.tokens.bg);
      if (first.id !== 'high-contrast' || first.bg !== want) throw new Error(`first frame ${JSON.stringify(first)}, wanted high-contrast on ${want}`);
      await intoProject(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      return `first frame ${first.id} ${first.bg}`;
    });

    await step('P2 #20: cleanup: the smoke theme files are removed and the theme setting is what it was', async () => {
      const done = await cleanupThemes();
      const listing = await invoke('themes_list', {});
      const left = [...listing.files.filter((f) => /^smoke-/.test(f.file)).map((f) => f.file), ...(await smokeFiles())];
      if (left.length) throw new Error(`still there: ${left.join(', ')}`);
      return done;
    });

    let reviewScene;
    const reviewText = async () => (await readFile(reviewScene, 'utf8')).replace(/\r/g, '');
    const active = (sel) => page.evaluate((s) => !!document.activeElement?.matches(s), sel);

    await step('M6a #27: select a phrase, Comment in the bubble, type a comment: comment-note + comment-leader and {==…==}{>>…<<} in the .md (smoke-comment.png)', async () => {
      const width = await page.evaluate(() => innerWidth);
      if (width < 1181) throw new Error(`the window is ${width} px wide: the margin (and its notes) needs ≥ 1,181 px`);
      const root = (await invoke('binder_tree', {})).manuscript.id;
      await invoke('node_create', { parent: root, kind: 'doc', title: 'Review scene' });
      reviewScene = join(project.path, 'manuscript', 'Review scene.md');
      await poll(() => exists(reviewScene), { what: reviewScene });
      await reloadInto(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      await openRow('Review scene.md');
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      await page.locator(UI.editor).first().click();
      await page.keyboard.type('The harbour light.', { delay: 15 });
      await poll(async () => (await reviewText()).includes('The harbour light.'), { timeout: 8000, what: 'the typed text on disk' });
      await page.keyboard.press('End');
      await page.keyboard.press('ArrowLeft');
      for (let i = 0; i < 'harbour light'.length; i++) await page.keyboard.press('Shift+ArrowLeft');
      await page.locator(UI.bubble).waitFor({ timeout: 5000 });
      await page.locator(UI.bubbleComment).click();
      await poll(() => active(UI.commentText), { what: 'the focus in comment-text' });
      await page.keyboard.type('Real comment', { delay: 15 });
      await page.keyboard.press('Enter');
      await poll(() => active('[data-testid="editor-host"] .cm-content'), { what: 'the focus back in the editor' });
      await page.locator(UI.commentNote).waitFor({ timeout: 5000 });
      await page.locator(UI.commentLeader).first().waitFor({ state: 'attached', timeout: 5000 });
      const text = await poll(async () => {
        const t = await reviewText();
        return t.includes('{==harbour light==}{>>Real comment<<}') ? t : undefined;
      }, { timeout: 8000, what: '{==harbour light==}{>>Real comment<<} in the .md' });
      await page.mouse.move(2, 2);
      await page.waitForTimeout(500);
      await page.screenshot({ path: join(OUT, 'smoke-comment.png') });
      return `${JSON.stringify(bodyOf(text).trim())}; comment-note and comment-leader shown`;
    });

    await step('M6a #27: Ctrl+Alt+F after the sentence, type the note: [^1] and [^1]: … in the .md (smoke-footnote.png)', async () => {
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+Home');
      await page.keyboard.press('End');
      await page.keyboard.press('Control+Alt+f');
      await poll(() => active(UI.footnoteText), { what: 'the focus in footnote-text' });
      await page.keyboard.type('Real footnote', { delay: 15 });
      await page.keyboard.press('Enter');
      await poll(() => active('[data-testid="editor-host"] .cm-content'), { what: 'the focus back in the editor' });
      await page.locator(UI.footnoteNote).waitFor({ timeout: 5000 });
      await page.locator(UI.footnoteLeader).first().waitFor({ state: 'attached', timeout: 5000 });
      const text = await poll(async () => {
        const t = await reviewText();
        return t.includes('[^1]') && t.includes('\n[^1]: Real footnote') ? t : undefined;
      }, { timeout: 8000, what: '[^1] and the definition in the .md' });
      await page.mouse.move(2, 2);
      await page.waitForTimeout(500);
      await page.screenshot({ path: join(OUT, 'smoke-footnote.png') });
      return JSON.stringify(bodyOf(text).trim());
    });

    await step('M6a #27: DOCX with comments: keep and suggestions: marked (raw IPC): comments.xml, footnotes.xml, their overrides and relationships, a w:ins', async () => {
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+Home');
      await page.keyboard.press('End');
      await page.keyboard.insertText(' {++inserted++}');
      await poll(async () => (await reviewText()).includes('{++inserted++}'), { timeout: 8000, what: '{++inserted++} in the .md' });
      const outDir = join(dirname(project.path), 'out-review');
      await mkdir(outDir, { recursive: true });
      const cfg = await invoke('compile_config', {});
      const base = cfg.presets.find((p) => p.format === 'docx');
      const preset = { ...base, comments: 'keep', suggestions: 'marked' };
      const path = join(outDir, 'smoke-review.docx');
      const r = await invoke('compile', { preset, path });
      const bytes = await readFile(path);
      if (bytes.length !== r.bytes) throw new Error(`the file has ${bytes.length} B, the result says ${r.bytes}`);
      const entries = zipEntries(bytes);
      const read = (name) => zipRead(bytes, entries, name).toString('utf8');
      const comments = read('word/comments.xml');
      const nComments = (comments.match(/<w:comment\b/g) ?? []).length;
      if (nComments !== 1 || !comments.includes('Real comment')) throw new Error(`word/comments.xml: ${nComments} w:comment, text ${comments.includes('Real comment')}`);
      if (!read('word/footnotes.xml').includes('Real footnote')) throw new Error('word/footnotes.xml has no "Real footnote"');
      const types = read('[Content_Types].xml');
      for (const part of ['/word/comments.xml', '/word/footnotes.xml']) if (!types.includes(`PartName="${part}"`)) throw new Error(`[Content_Types].xml has no Override for ${part}`);
      const rels = read('word/_rels/document.xml.rels');
      for (const t of ['comments.xml', 'footnotes.xml']) if (!new RegExp(`Target="${t}"`).test(rels)) throw new Error(`document.xml.rels has no Target="${t}"`);
      const doc = read('word/document.xml');
      if (!doc.includes('<w:ins')) throw new Error('word/document.xml has no <w:ins');
      if (!doc.includes('w:commentRangeStart') || !doc.includes('w:commentReference')) throw new Error('word/document.xml has no comment range / reference');
      await rm(outDir, { recursive: true, force: true }).catch(() => {});
      return `${bytes.length} B: 1 w:comment, footnote text, 2 overrides, 2 relationships, w:ins; warnings ${JSON.stringify(r.warnings)}`;
    });

    await step('M6a #27: EPUB with the footnote and the suggestion marked (raw IPC) for epubcheck from WSL', async () => {
      const outDir = join(dirname(project.path), 'out-review-epub');
      await mkdir(outDir, { recursive: true });
      const cfg = await invoke('compile_config', {});
      const base = cfg.presets.find((p) => p.format === 'epub');
      const path = join(outDir, 'smoke-review.epub');
      const r = await invoke('compile', { preset: { ...base, suggestions: 'marked' }, path });
      const bytes = await readFile(path);
      if (bytes.length !== r.bytes) throw new Error(`the file has ${bytes.length} B, the result says ${r.bytes}`);
      const entries = zipEntries(bytes);
      const notes = [...entries.keys()].find((k) => k.endsWith('notes.xhtml'));
      if (!notes || !zipRead(bytes, entries, notes).toString('utf8').includes('Real footnote')) throw new Error('epub: notes.xhtml has no "Real footnote"');
      if (!entries.size) throw new Error('empty epub');
      m6aEpub = path;
      return `${bytes.length} B at ${path}`;
    });

    const reopenProject = async () => {
      await poll(async () => ipcInFlight === 0 && Date.now() - ipcLastAt >= 300, { timeout: 5000, interval: 25, what: 'no IPC for 300 ms before the reload' }).catch(() => {});
      await reloadInto(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
    };
    const docsOf = (tree) => {
      const out = [];
      const walkNode = (n) => (n.kind === 'doc' ? out.push(n) : n.children.forEach(walkNode));
      walkNode(tree.manuscript);
      return out;
    };

    await step('M6b #25: revision: raw revision_start writes r1/<id>.md byte-identical and round.yaml; a typed phrase is one round-1 mark in --rev-1; the 60 KB scene keeps up with a round active (smoke-revision.png)', async () => {
      const docs = docsOf(await invoke('binder_tree', {}));
      if (docs.length < 3) throw new Error(`only ${docs.length} docs in the smoke project`);
      const status = await invoke('revision_start', {});
      if (status.current !== 1 || status.rounds.length !== 1 || status.rounds[0].docs !== docs.length) throw new Error(`revision_start: ${JSON.stringify(status)} for ${docs.length} docs`);
      const dir = join(project.path, '.kalem', 'revisions', 'r1');
      for (const d of docs) {
        const body = (await invoke('doc_read', { id: d.id })).body;
        const disk = await readFile(join(dir, `${d.id}.md`)).catch(() => {
          throw new Error(`no baseline ${d.id}.md for ${d.title}`);
        });
        if (Buffer.compare(disk, Buffer.from(body, 'utf8')) !== 0) throw new Error(`${d.title}: the baseline (${disk.length} B) is not its body (${Buffer.byteLength(body)} B) byte for byte`);
      }
      const yaml = (await readFile(join(dir, 'round.yaml'), 'utf8')).replace(/\r/g, '');
      if (!/^round: 1$/m.test(yaml) || !/^started: \d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d\d:\d\d$/m.test(yaml) || !new RegExp(`^docs: ${docs.length}$`, 'm').test(yaml)) throw new Error(`round.yaml:\n${yaml}`);
      const stray = (await walk(join(project.path, '.kalem', 'revisions'))).filter((f) => !/^r1\/([\w-]+\.md|round\.yaml)$/.test(f));
      if (stray.length) throw new Error(`unexpected files in .kalem/revisions: ${stray.join(', ')}`);
      await reopenProject();
      await openRow(basename(file));
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      await poll(async () => (await page.locator(UI.revisionPill).getAttribute('data-round')) === '1', { what: 'the pill reading Revision 1' });
      const phrase = 'Revised words';
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+End');
      const since = (await ipcLog()).length;
      await page.keyboard.type(phrase, { delay: 25 });
      await poll(async () => (await page.locator(UI.revMark(1)).allInnerTexts()).join('') === phrase, { timeout: 2000, what: `exactly "${phrase}" as round-1 marks within 2 s` });
      let answer = null;
      await poll(
        async () => {
          answer = (await ipcLog()).slice(since).find((e) => e.cmd === 'revision_marks' && e.result && typeof e.args?.body === 'string' && e.args.body.includes(phrase)) ?? null;
          return !!answer;
        },
        { timeout: 5000, what: 'a revision_marks answer for the typed phrase' },
      );
      const sent = answer.args.body;
      const rust = answer.result.marks ?? [];
      if (!rust.length) throw new Error('revision_marks answered no marks for the typed phrase');
      const named = rust.map((m) => sent.slice(m.from, m.to)).join('');
      if (named !== phrase || rust.some((m) => m.round !== 1)) throw new Error(`revision_marks named ${JSON.stringify(rust)} = "${named}", expected "${phrase}" in round 1`);
      await page.waitForTimeout(150);
      const shown = (await page.locator(UI.revMark(1)).allInnerTexts()).join('');
      if (shown !== phrase) throw new Error(`after Rust's answer the round-1 marks read "${shown}", expected "${phrase}"`);
      const marks = await page.locator(UI.revMark(1)).evaluateAll((els) => els.map((e) => ({ color: getComputedStyle(e).color, line: getComputedStyle(e).textDecorationLine })));
      if (!marks.length) throw new Error('no round-1 mark after the answer');
      const want = await computedColor('var(--rev-1)');
      for (const m of marks) if (m.color !== want || !m.line.includes('underline')) throw new Error(`a mark is ${m.color} / ${m.line}, expected ${want} underlined`);
      if (await page.locator(UI.revMark(2)).count()) throw new Error('a round-2 mark in a one-round project');
      await poll(async () => (await readFile(file, 'utf8')).includes(phrase), { timeout: 6000, what: 'the typed phrase on disk' });
      const t = await typingLatency('Kai **menulis** surat. The *lantern* swung. '.repeat(6).slice(0, 200));
      if (t.n < 180 || t.p95 >= 33.4) throw new Error(`with a round active: n=${t.n} p50 ${t.p50.toFixed(1)} p95 ${t.p95.toFixed(1)} max ${t.max.toFixed(1)} ms`);
      await page.keyboard.press('Escape');
      await page.screenshot({ path: join(OUT, 'smoke-revision.png') });
      await page.locator(UI.revisionPill).click();
      await page.locator(UI.revisionEnd).click();
      await page.locator(UI.confirmSheet).waitFor({ timeout: 5000 });
      await page.locator(UI.confirmOk).click();
      await poll(async () => (await walk(join(project.path, '.kalem', 'revisions'))).length === 0, { timeout: 8000, what: 'the rounds removed' });
      await poll(async () => (await page.locator(UI.revisionPill).getAttribute('data-round')) === '', { what: 'the pill back to Revision' });
      const versions = await invoke('history_list', { id: null });
      const checkpoint = versions.find((v) => v.reason === 'before_revision_end');
      if (!checkpoint) throw new Error(`no before_revision_end checkpoint in ${versions.map((v) => v.reason).join(', ')}`);
      return `r1 byte-identical for ${docs.length} docs; "${phrase}" in ${want} (Rust's answer: ${rust.length} mark(s) on it); 60 KB with a round: p50 ${t.p50.toFixed(1)} ms, p95 ${t.p95.toFixed(1)} ms; before_revision_end checkpoint made`;
    });

    await step('M6b #25: research: raw research_import of a PNG and a 3-page PDF; the rows open (img decodes, PDF page 1 paints, no CSP violation); the scheme serves the PDF with CORS and refuses others (smoke-research-image.png, smoke-research-pdf.png)', async () => {
      await needFixtures('research');
      const png = await readFile(join(FIXTURES, 'research', 'shiomi-map-1200x800.png')).catch(() => {
        throw new Error(`missing fixture ${join(FIXTURES, 'research', 'shiomi-map-1200x800.png')} (run-smoke.sh copies e2e/fixtures/research)`);
      });
      const pdf = await readFile(join(FIXTURES, 'research', 'ferry-timetable-1989.pdf'));
      const pngPath = join(tmpdir(), 'smoke-map.png');
      const pdfPath = join(tmpdir(), 'smoke-timetable.pdf');
      await writeFile(pngPath, png);
      await writeFile(pdfPath, pdf);
      try {
        const out = await invoke('research_import', { paths: [pngPath, pdfPath] });
        if (out.added.length !== 2 || out.skipped.length) throw new Error(`research_import: ${JSON.stringify(out)}`);
        const kept = [
          [png, join(project.path, 'research', 'smoke-map.png')],
          [pdf, join(project.path, 'research', 'smoke-timetable.pdf')],
        ];
        for (const [bytes, path] of kept) {
          const got = await readFile(path).catch(() => {
            throw new Error(`${path} was not written`);
          });
          if (Buffer.compare(got, bytes) !== 0) throw new Error(`${path} is not byte-identical to the source`);
        }
      } finally {
        await rm(pngPath, { force: true });
        await rm(pdfPath, { force: true });
      }
      await reopenProject();
      await page.evaluate(() => {
        if (!Object.isFrozen(Object.prototype)) throw new Error('Object.prototype is not frozen');
        window.__csp = [];
        document.addEventListener('securitypolicyviolation', (e) => window.__csp.push(`${e.violatedDirective} ${e.blockedURI}`));
      });
      const mark = issues.length;
      const open = async (title) => {
        await page.locator(UI.researchSection).scrollIntoViewIfNeeded();
        await page.locator(UI.researchRow).filter({ hasText: title }).first().click();
        await page.locator(UI.researchView).waitFor({ timeout: 8000 });
      };
      await open('smoke-map');
      const img = page.locator(UI.researchImage);
      const shown = await poll(async () => {
        const r = await img.evaluate((el) => ({ w: el.naturalWidth, src: el.currentSrc || el.src }));
        return r.w ? r : undefined;
      }, { what: 'the picture drawn' });
      if (shown.w !== 1200 || !shown.src.startsWith('http://kalem-asset.localhost/')) throw new Error(`the picture: ${JSON.stringify(shown)}`);
      await page.screenshot({ path: join(OUT, 'smoke-research-image.png') });
      await open('smoke-timetable');
      const first = page.locator(UI.researchPdfPage).first();
      await poll(async () => (await first.getAttribute('data-rendered')) === 'true', { timeout: 15_000, what: 'page 1 of the PDF rendered' });
      const colours = await page.evaluate(() => {
        const c = document.querySelector('[data-testid="research-pdf-page"][data-page="1"] canvas');
        const g = c.getContext('2d');
        const seen = new Set();
        for (let i = 0; i < 32; i++) for (let j = 0; j < 32; j++) seen.add(g.getImageData(Math.floor(((i + 0.5) * c.width) / 32), Math.floor(((j + 0.5) * c.height) / 32), 1, 1).data.join(','));
        return seen.size;
      });
      if (colours < 3) throw new Error(`page 1 of the PDF is ${colours} colour(s): nothing painted`);
      const pages = await page.locator(UI.researchPdfPage).count();
      if (pages !== 3) throw new Error(`${pages} pages shown, expected 3`);
      await page.screenshot({ path: join(OUT, 'smoke-research-pdf.png') });
      const csp = await page.evaluate(() => window.__csp);
      if (csp.length) throw new Error(`security policy violations: ${csp.join(' | ')}`);
      if (issues.length > mark) throw new Error(issues.slice(mark).map((i) => `[${i.type}] ${i.text}`).join('\n'));

      await writeFile(join(project.path, 'manuscript', 'smoke-x.pdf'), pdf);
      await writeFile(join(project.path, '_assets', 'smoke-x.pdf'), pdf).catch(() => {});
      const statuses = new Map();
      const onResponse = (r) => statuses.set(r.url(), r.status());
      page.on('response', onResponse);
      const base = 'http://kalem-asset.localhost/';
      const issuesBefore = issues.length;
      try {
        const url = await page.evaluate(() => window.__TAURI_INTERNALS__.convertFileSrc('research/smoke-timetable.pdf', 'kalem-asset'));
        const got = await page.evaluate(async (u) => {
          const r = await fetch(u);
          const b = new Uint8Array(await r.arrayBuffer());
          return { status: r.status, type: r.headers.get('content-type'), head: String.fromCharCode(...b.slice(0, 5)), size: b.length };
        }, url);
        if (got.status !== 200 || got.head !== '%PDF-' || !/application\/pdf/.test(got.type ?? '') || got.size !== pdf.length) throw new Error(`fetch of the research PDF: ${JSON.stringify(got)}`);
        const refused = ['manuscript%2Fsmoke-x.pdf', '_assets%2Fsmoke-x.pdf', 'smoke-x.pdf', '..%2Fkalem.yaml', 'research%2F..%2Fkalem.yaml', 'research%2F..%2F..%2Fsmoke-x.pdf'];
        const fetched = new Map();
        for (const r of refused) {
          fetched.set(r, await page.evaluate((u) => fetch(u).then((x) => x.status, () => 'blocked'), `${base}${r}`));
        }
        await page.waitForTimeout(300);
        for (const r of refused) {
          const status = statuses.get(`${base}${r}`);
          const got = fetched.get(r);
          const ok = status === 403 || status === 404 || (status === undefined && got === 'blocked');
          if (!ok) throw new Error(`${decodeURIComponent(r)}: fetch ${got}, on the wire ${status ?? 'nothing'}; expected a refusal (403)`);
        }
      } finally {
        page.off('response', onResponse);
        await rm(join(project.path, 'manuscript', 'smoke-x.pdf'), { force: true });
        await rm(join(project.path, '_assets', 'smoke-x.pdf'), { force: true });
        const kept = issues.slice(issuesBefore).filter((i) => !(i.type === 'console.error' && /Failed to load resource|CORS|Access to fetch/.test(i.text)) && i.type !== 'requestfailed');
        issues.splice(issuesBefore, issues.length - issuesBefore, ...kept);
      }
      return `img ${shown.w} px; PDF 3 pages, ${colours} colours on page 1; the scheme: 200 + CORS for research/, refused (blocked / 403) for manuscript/, _assets/, the root and ..`;
    });

    await step('M6b #25: web clip: a node:http server on 127.0.0.1 serves the webclip fixtures; the clip sheet saves the article (title, source, fetched, ../_assets pictures); a closed port -> offline -> the pasted text is saved with source: (smoke-clip.png)', async () => {
      await needFixtures('web clip');
      const root = join(FIXTURES, 'webclip');
      if (!(await exists(join(root, 'article.html')))) throw new Error(`missing fixture ${join(root, 'article.html')} (run-smoke.sh copies src-tauri/tests/fixtures/webclip)`);
      const server = await serveFolder(root);
      try {
        const researchDir = join(project.path, 'research');
        const before = new Set(await walk(researchDir));
        const openClip = async () => {
          await page.locator(UI.researchSection).scrollIntoViewIfNeeded();
          await page.locator(UI.researchAdd).click();
          await page.locator(UI.researchAddClip).click();
          await page.locator(UI.clipSheet).waitFor({ timeout: 5000 });
        };
        const url = `http://127.0.0.1:${server.port}/article.html`;
        await openClip();
        await page.keyboard.type(url);
        await page.keyboard.press('Enter');
        await page.locator(UI.clipSheet).waitFor({ state: 'hidden', timeout: 30_000 }).catch(async () => {
          const err = await page.locator(UI.clipError).innerText().catch(() => '(no clip-error)');
          throw new Error(`the clip sheet did not close: ${err}`);
        });
        await page.locator(UI.researchKicker).waitFor({ timeout: 8000 });
        const made = (await walk(researchDir)).filter((f) => !before.has(f) && f.endsWith('.md'));
        if (made.length !== 1) throw new Error(`expected one new note in research/, found ${JSON.stringify(made)}`);
        const text = (await readFile(join(researchDir, ...made[0].split('/')), 'utf8')).replace(/\r/g, '');
        const front = text.slice(0, text.indexOf('\n---\n', 4));
        for (const re of [/^id: \S+$/m, /^title: .+$/m, new RegExp(`^source: ${url.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`, 'm'), /^fetched: \d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d\d:\d\d$/m]) {
          if (!re.test(front)) throw new Error(`the note's frontmatter lacks ${re}:\n${front}`);
        }
        const pics = [...text.matchAll(/!\[[^\]]*\]\(\.\.\/_assets\/([^)\s]+)\)/g)].map((m) => decodeURIComponent(m[1]));
        if (!pics.length) throw new Error(`no ![…](../_assets/…) picture in the note:\n${text.slice(0, 800)}`);
        for (const f of pics) if (!(await exists(join(project.path, '_assets', f)))) throw new Error(`${f} is not in _assets/`);
        const gone = `http://127.0.0.1:${await closedPort()}/gone`;
        await openClip();
        await page.keyboard.type(gone);
        await page.keyboard.press('Enter');
        await page.locator(`${UI.clipError}[data-reason="offline"]`).waitFor({ timeout: 15_000 });
        await page.locator(UI.clipFallback).waitFor({ timeout: 3000 });
        await poll(async () => page.evaluate(() => document.activeElement?.getAttribute('data-testid') === 'clip-text'), { what: 'the focus in the text box' });
        await page.keyboard.type('The lanterns were pasted by hand because the page was away.');
        await page.screenshot({ path: join(OUT, 'smoke-clip.png') });
        await page.locator(UI.clipSaveText).click();
        await page.locator(UI.clipSheet).waitFor({ state: 'hidden', timeout: 8000 });
        const after = (await walk(researchDir)).filter((f) => !before.has(f) && f.endsWith('.md') && f !== made[0]);
        if (after.length !== 1) throw new Error(`expected one more note, found ${JSON.stringify(after)}`);
        const pasted = (await readFile(join(researchDir, ...after[0].split('/')), 'utf8')).replace(/\r/g, '');
        if (!pasted.includes(`\nsource: ${gone}\n`) || !pasted.includes('The lanterns were pasted by hand')) throw new Error(`the pasted note:\n${pasted}`);
        return `${made[0]} (${pics.length} picture(s) in _assets/), ${after[0]} with source: ${gone}`;
      } finally {
        await server.close();
      }
    });

    const plotProject = { path: `${project.path}-plot`, title: `Plot smoke ${Date.now() % 100000}` };
    const readPlotFile = async (...parts) => (await readFile(join(plotProject.path, ...parts), 'utf8')).replace(/\r/g, '');
    let stubId = null;

    await step('M7a #25: grid-first: Ctrl+5 shows plot-empty; Add plotline and Add column write kalem.yaml; a stub typed in (Chapter 1 x Main plot) makes the chapter, the scene (exact bytes) and fills the same card (smoke-plot-stub.png)', async () => {
      await invoke('project_close', {}).catch(() => {});
      await invoke('project_create', { path: plotProject.path, title: plotProject.title });
      await invoke('project_close', {});
      await reloadInto(plotProject.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      await page.keyboard.press('Control+5');
      await page.locator(UI.plotEmpty).waitFor({ timeout: 5000 });

      await page.locator(UI.plotAddPlotline).click();
      await page.locator('input:focus').waitFor({ timeout: 3000 });
      await page.keyboard.type('Main plot');
      await page.keyboard.press('Enter');
      const yaml1 = await poll(async () => {
        const y = await readPlotFile('kalem.yaml');
        return y.includes('  - { id: main, name: Main plot }') ? y : null;
      }, { what: 'the plotlines line in kalem.yaml' }).catch(async (e) => {
        throw new Error(`${e.message}\nkalem.yaml:\n${await readPlotFile('kalem.yaml')}`);
      });
      if (!/^statuses: .*\nplotlines:\n  - \{ id: main, name: Main plot \}\n/m.test(yaml1)) throw new Error(`plotlines not right after statuses:\n${yaml1}`);

      await page.locator(UI.plotAddColumn).click();
      const yaml2 = await poll(async () => {
        const y = await readPlotFile('kalem.yaml');
        return /^plot:\n  columns:\n    - \{ id: \w{8}, title: Chapter 1, parent: \w+ \}\n/m.test(y) ? y : null;
      }, { what: 'the columns: line in kalem.yaml' }).catch(async (e) => {
        throw new Error(`${e.message}\nkalem.yaml:\n${await readPlotFile('kalem.yaml')}`);
      });
      const placeholderId = /columns:\n    - \{ id: (\w{8}),/.exec(yaml2)[1];

      const cell = page.locator(UI.plotCell('main')).first();
      await cell.focus();
      await page.keyboard.type('Mara finds the letter');
      await page.keyboard.press('Enter');
      const t0 = Date.now();
      const made = await poll(
        async () => {
          const scene = await readPlotFile('manuscript', 'Chapter 1', 'Mara finds the letter.md');
          const id = /^id: (\S+)$/m.exec(scene)?.[1];
          const order = (await readPlotFile('manuscript', 'Chapter 1', '_folder.yaml')).split('\n').find((l) => l.startsWith('order:'));
          return id && order === `order: [${id}]` ? { scene, id, order } : null;
        },
        { timeout: 2000, interval: 25, what: 'the stub .md and Chapter 1\'s order line naming it, within 2 s' },
      ).catch(async (e) => {
        const show = async (...f) => readPlotFile(...f).catch(() => '(missing)');
        throw new Error(`${e.message}\nthe stub: ${await show('manuscript', 'Chapter 1', 'Mara finds the letter.md')}\n_folder.yaml: ${await show('manuscript', 'Chapter 1', '_folder.yaml')}`);
      });
      const madeMs = Date.now() - t0;
      if (madeMs > 2000) throw new Error(`the stub took ${madeMs} ms to reach disk (DoD: within 2 s)`);
      const { scene, order } = made;
      stubId = made.id;
      const want = `---\nid: ${stubId}\ntitle: Mara finds the letter\nstatus: idea\nmeta:\n  plotlines: [main]\n---\n`;
      if (scene !== want) throw new Error(`the stub is ${JSON.stringify(scene)}, expected ${JSON.stringify(want)}`);
      const yaml3 = await poll(async () => {
        const y = await readPlotFile('kalem.yaml');
        return y.includes(placeholderId) ? null : y;
      }, { what: 'the placeholder line gone from kalem.yaml' });
      if (/^plot:/m.test(yaml3)) throw new Error(`kalem.yaml still has plot:\n${yaml3}`);
      const row = page.locator(UI.row('Mara finds the letter.md'));
      await row.waitFor({ timeout: 5000 });
      if (!(await row.getAttribute('title'))?.includes('Chapter 1/')) throw new Error(`Contents shows the scene as ${await row.getAttribute('title')}`);
      const card = page.locator(UI.plotCard(stubId));
      await card.waitFor({ timeout: 3000 });
      if ((await card.getAttribute('data-stub')) !== 'true') throw new Error('the new card is not a stub');
      if (!(await card.evaluate((el) => el === document.activeElement))) throw new Error('the new card does not have the focus');
      await page.screenshot({ path: join(OUT, 'smoke-plot-stub.png') });

      await page.keyboard.press('Enter');
      await poll(async () => (await card.getAttribute('aria-current')) === 'true', { timeout: 3000, what: 'the card selected before opening Write' });
      await page.keyboard.press('Enter');
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      await page.locator(UI.editor).first().click();
      await page.keyboard.type('She reads it twice.', { delay: 20 });
      await poll(async () => (await readPlotFile('manuscript', 'Chapter 1', 'Mara finds the letter.md')).includes('She reads it twice.'), { timeout: 6000, what: 'the sentence on disk' });
      await page.keyboard.press('Control+5');
      const filled = page.locator(UI.plotCard(stubId));
      await filled.waitFor({ timeout: 5000 });
      await poll(async () => (await filled.getAttribute('data-stub')) === 'false', { timeout: 3000, what: 'data-stub="false" on the same card' });
      const count = filled.locator('[data-testid="plot-card-count"]');
      await poll(async () => /^4\D/.test(((await count.textContent()) ?? '').trim()), { timeout: 3000, what: 'the filled card counting 4 words' }).catch(async (e) => {
        throw new Error(`${e.message}: it reads ${JSON.stringify(await count.textContent())}`);
      });
      return `the stub's files on disk ${madeMs} ms after Enter: ${order}; the card ${stubId} filled (${(await count.textContent())?.trim()})`;
    });

    await step('M7a #25: move: a second stub in a new column (Chapter 2), then Alt+Right on the first card = one node_move (both order lines, the file moves; smoke-plot-move.png)', async () => {
      await page.locator(UI.plotAddColumn).click();
      await poll(async () => (await readPlotFile('kalem.yaml')).includes('title: Chapter 2'), { what: 'the second placeholder' });
      const second = page.locator(UI.plotCell('main')).nth(1);
      await second.focus();
      await page.keyboard.type('Kai reads the stamp');
      await page.keyboard.press('Enter');
      await poll(async () => readPlotFile('manuscript', 'Chapter 2', '_folder.yaml'), { timeout: 3000, what: 'Chapter 2 made on disk' });
      const ch1Before = await readPlotFile('manuscript', 'Chapter 1', '_folder.yaml');
      const ch2Before = await readPlotFile('manuscript', 'Chapter 2', '_folder.yaml');
      const since = (await ipcLog()).length;
      await page.locator(UI.plotCard(stubId)).focus();
      await page.keyboard.press('Alt+ArrowRight');
      await poll(async () => (await exists(join(plotProject.path, 'manuscript', 'Chapter 2', 'Mara finds the letter.md'))) && !(await exists(join(plotProject.path, 'manuscript', 'Chapter 1', 'Mara finds the letter.md'))), { timeout: 4000, what: 'the file moved to Chapter 2' });
      const movesNow = async () => (await ipcLog()).slice(since).filter((e) => e.type === 'invoke' && e.cmd === 'node_move');
      await poll(async () => (await movesNow()).length > 0, { timeout: 3000, what: 'the node_move in the IPC log' }).catch(() => {});
      await page.waitForTimeout(300);
      const moves = await movesNow();
      if (moves.length !== 1) throw new Error(`${moves.length} node_move calls: ${JSON.stringify(moves.map((m) => m.args))}`);
      const ch1After = await readPlotFile('manuscript', 'Chapter 1', '_folder.yaml');
      const ch2After = await readPlotFile('manuscript', 'Chapter 2', '_folder.yaml');
      const d1 = diffLines(ch1Before, ch1After);
      const d2 = diffLines(ch2Before, ch2After);
      if (d1.removed.length !== 1 || !d1.removed[0].startsWith('order:') || d1.added.length !== 1 || !d1.added[0].startsWith('order:')) throw new Error(`Chapter 1's _folder.yaml: ${JSON.stringify(d1)}`);
      if (d2.removed.length !== 1 || d2.added.length !== 1 || !d2.added[0].includes(stubId)) throw new Error(`Chapter 2's _folder.yaml: ${JSON.stringify(d2)}`);
      await page.screenshot({ path: join(OUT, 'smoke-plot-move.png') });
      return `one node_move; ${d1.added[0]} / ${d2.added[0]}`;
    });

    await step('M7a #25: beats: Save the Cat in plot-structure writes structure: save-the-cat; the card menu Beat > Midpoint writes beat: midpoint and the Write kicker shows the chip (smoke-beat.png)', async () => {
      await page.locator(UI.plotStructure).click();
      await page.locator('[role="option"][data-value="save-the-cat"]').click();
      await poll(async () => (await readPlotFile('kalem.yaml')).includes('  structure: save-the-cat'), { what: 'structure: save-the-cat in kalem.yaml' });
      await page.locator(UI.plotCard(stubId)).focus();
      await page.keyboard.press('Shift+F10');
      await page.locator('[data-testid="plot-card-menu-beat"]').click();
      await page.locator('[data-testid="plot-card-menu-beat-midpoint"]').click();
      await poll(async () => (await readPlotFile('manuscript', 'Chapter 2', 'Mara finds the letter.md')).includes('\n  beat: midpoint\n'), { timeout: 4000, what: 'beat: midpoint in the .md' });
      const beatCard = page.locator(UI.plotCard(stubId));
      await beatCard.focus();
      if ((await beatCard.getAttribute('aria-current')) !== 'true') {
        await page.keyboard.press('Enter');
        await poll(async () => (await beatCard.getAttribute('aria-current')) === 'true', { timeout: 3000, what: 'the card selected before opening Write' });
      }
      await page.keyboard.press('Enter');
      const chip = page.locator(UI.beatChip);
      await chip.waitFor({ timeout: 8000 });
      const text = (await chip.innerText()).trim();
      if (!/midpoint/i.test(text)) throw new Error(`the beat chip reads "${text}"`);
      await page.waitForFunction(() =>
        document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity),
      );
      await page.screenshot({ path: join(OUT, 'smoke-beat.png') });
      return `chip "${text}"`;
    });

    const m7bProject = { path: `${project.path}-m7b`, title: `Plan smoke ${Date.now() % 100000}` };
    const readM7b = async (...parts) => (await readFile(join(m7bProject.path, ...parts), 'utf8')).replace(/\r/g, '');
    const LOGLINE = 'A ferry that never came.';

    await step('M7b #29: plot-plan opens step 1; "A ferry that never came." + Enter writes logline: into kalem.yaml within 2 s; a chapter with a synopsis in step 4 (smoke-plan.png)', async () => {
      await invoke('project_close', {}).catch(() => {});
      await invoke('project_create', { path: m7bProject.path, title: m7bProject.title });
      await invoke('project_close', {});
      await reloadInto(m7bProject.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      await page.keyboard.press('Control+5');
      await page.locator(UI.plotEmpty).waitFor({ timeout: 5000 });
      await page.locator(UI.plotEmptyPlan).waitFor({ timeout: 5000 });
      await page.locator(UI.plotPlan).click();
      await page.locator(UI.planView).waitFor({ timeout: 5000 });
      if ((await page.locator(UI.planView).getAttribute('data-step')) !== '1') throw new Error(`the Plan opened on step ${await page.locator(UI.planView).getAttribute('data-step')}`);
      await poll(async () => page.locator(UI.planLogline).evaluate((el) => el === document.activeElement), { what: 'the focus in the sentence field' });
      await page.keyboard.type(LOGLINE);
      await page.keyboard.press('Enter');
      const t0 = Date.now();
      const yaml = await poll(async () => {
        const y = await readM7b('kalem.yaml');
        return y.includes(`\nlogline: ${LOGLINE}\n`) ? y : null;
      }, { timeout: 2000, interval: 25, what: 'logline: in kalem.yaml within 2 s' }).catch(async (e) => {
        throw new Error(`${e.message}\nkalem.yaml:\n${await readM7b('kalem.yaml')}`);
      });
      const ms = Date.now() - t0;
      const lines = yaml.split('\n');
      if (lines.indexOf(`logline: ${LOGLINE}`) !== lines.findIndex((l) => l.startsWith('title:')) + 1) throw new Error(`logline is not right after title:\n${yaml}`);
      await page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity));
      await page.screenshot({ path: join(OUT, 'smoke-plan.png') });
      await page.locator(UI.planStep(4)).click();
      await page.locator(UI.planFolderAdd).click();
      await page.keyboard.type('Chapter One');
      await page.keyboard.press('Enter');
      await poll(async () => page.locator(UI.planFolderSynopsis).first().evaluate((el) => el === document.activeElement), { what: 'the focus in the new chapter\'s synopsis' });
      await page.keyboard.type('The ferry never comes.');
      await page.keyboard.press('Enter');
      const folder = await poll(async () => {
        const f = await readM7b('manuscript', 'Chapter One', '_folder.yaml').catch(() => '');
        return /^synopsis: The ferry never comes\.$/m.test(f) ? f : null;
      }, { timeout: 3000, what: 'synopsis: in the new chapter\'s _folder.yaml' }).catch(async (e) => {
        throw new Error(`${e.message}\n_folder.yaml: ${await readM7b('manuscript', 'Chapter One', '_folder.yaml').catch(() => '(missing)')}`);
      });
      return `logline on disk ${ms} ms after Enter (right after title:); ${folder.trim().split('\n').find((l) => l.startsWith('synopsis:'))}`;
    });

    await step('M7b #29: the Names view (ja), name-family on row 1, + Father and + Mother chosen, Create all: three new files in codex\\characters\\, each with a family: line naming the other two (smoke-family.png)', async () => {
      await page.keyboard.press('Control+1');
      await openNamesView();
      await page.locator('[data-testid="names-cultures-toggle"]').click();
      const chips = page.locator(UI.namesCulture);
      for (let i = 0; i < (await chips.count()); i++) {
        const chip = chips.nth(i);
        const on = (await chip.getAttribute('aria-pressed')) === 'true';
        const ja = (await chip.getAttribute('data-culture')) === 'ja';
        if (on !== ja) await chip.click();
      }
      await page.locator('[data-testid="names-cultures-toggle"]').click();
      await poll(async () => (await page.locator(UI.nameRow).count()) > 0 && (await page.locator(UI.nameRow).first().getAttribute('data-culture')) === 'ja', { what: 'a ja list' });
      const row = page.locator(UI.nameRow).first();
      await row.hover();
      await row.locator(UI.nameFamily).click();
      await page.locator(UI.familyPanel).waitFor({ timeout: 5000 });
      const useExisting = page.locator('[data-testid="family-person-use-existing"]');
      if (await useExisting.count()) await useExisting.uncheck();
      for (const role of ['father', 'mother']) {
        await page.locator(UI.familyAdd(role)).click();
        const slot = page.locator(UI.familySlot(role));
        await slot.locator(UI.familyCandidate).first().waitFor({ timeout: 5000 });
        await slot.locator(UI.familyChoose).first().click();
        await poll(async () => (await slot.getAttribute('data-state')) === 'chosen', { what: `the ${role} chosen` });
      }
      await page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity));
      await page.screenshot({ path: join(OUT, 'smoke-family.png') });
      const dir = join(m7bProject.path, 'codex', 'characters');
      const before = new Set(await readdir(dir).catch(() => []));
      await page.locator(UI.familyCreateAll).click();
      const t0 = Date.now();
      const files = await poll(async () => {
        const now = (await readdir(dir).catch(() => [])).filter((f) => f.endsWith('.md') && !before.has(f));
        return now.length === 3 ? now : null;
      }, { timeout: 2000, interval: 25, what: 'three new files in codex\\characters\\ within 2 s' });
      const ms = Date.now() - t0;
      const texts = await Promise.all(files.map(async (f) => (await readFile(join(dir, f), 'utf8')).replace(/\r/g, '')));
      const ids = texts.map((t) => /^id: (\S+)$/m.exec(t)?.[1]);
      if (ids.some((x) => !x)) throw new Error(`a new file has no id:\n${texts.join('\n---\n')}`);
      texts.forEach((t, i) => {
        const line = t.split('\n').find((l) => l.startsWith('family:')) ?? '';
        const named = [...line.matchAll(/of: (\w+)/g)].map((m) => m[1]).sort();
        const others = ids.filter((_, j) => j !== i).sort();
        if (JSON.stringify(named) !== JSON.stringify(others)) throw new Error(`${files[i]}: "${line}" names ${named.join(', ')}, expected the other two ${others.join(', ')}`);
      });
      if (await exists(join(dir, '_folder.yaml'))) throw new Error('a _folder.yaml under codex\\');
      return `Create all: 3 files on disk ${ms} ms after the click, each naming the other two`;
    });

    await step('M7b #29: lore: New entry > Lore renamed "Obon", a scene typed "Obon came early." marks Obon (data-kind="lore"); the 60 KB step stays < 33 ms with it linked; entry-link off writes link: false and the mark goes (smoke-lore.png)', async () => {
      await reopenProject();
      await openRow(basename(file));
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      await page.locator(UI.codexNew).click();
      await page.locator(UI.codexNewKindLore).click();
      const loreDir = join(project.path, 'codex', 'lore');
      const made = await poll(async () => (await exists(loreDir)) && (await readdir(loreDir)).find((f) => f.endsWith('.md')), { what: 'a file in codex\\lore\\ (never codex\\lores\\)' });
      if (await exists(join(project.path, 'codex', 'lores'))) throw new Error('codex\\lores\\ exists');
      const box = page.locator('[data-testid="codex-section"]').getByRole('textbox').first();
      await box.waitFor({ timeout: 5000 });
      await page.keyboard.press('Control+A');
      await page.keyboard.type('Obon', { delay: 15 });
      await page.keyboard.press('Enter');
      const entry = join(loreDir, made);
      const text = await poll(async () => {
        const t = (await readFile(entry, 'utf8')).replace(/\r/g, '');
        return /^title: Obon$/m.test(t) ? t : null;
      }, { what: 'title: Obon in the lore file' });
      if (!/^kind: lore$/m.test(text) || /^link:/m.test(text)) throw new Error(`the lore file:\n${text}`);
      const templates = (await readdir(join(project.path, 'templates')).catch(() => [])).sort();
      if (!templates.includes('lore.md')) throw new Error(`templates\\: ${templates.join(', ')}`);
      await openRow(basename(file));
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+End');
      await page.keyboard.type('\n\nObon came early.', { delay: 20 });
      await poll(async () => (await page.locator(UI.loreMark).filter({ hasText: /^Obon$/ }).count()) >= 1, { timeout: 3000, what: '"Obon" marked as lore' });
      await page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity));
      await page.screenshot({ path: join(OUT, 'smoke-lore.png') });
      const t = await typingLatency('Kai menulis surat. Obon came early. '.repeat(6).slice(0, 200));
      if (t.n < 180 || t.p95 >= 33.4) throw new Error(`with lore linked: n=${t.n} p50 ${t.p50.toFixed(1)} p95 ${t.p95.toFixed(1)} max ${t.max.toFixed(1)} ms`);
      await page.locator(UI.codexRow).filter({ hasText: /^\s*Obon/ }).first().click();
      await page.locator(UI.entryLink).waitFor({ timeout: 5000 });
      await page.locator(UI.entryLink).click();
      const off = await poll(async () => {
        const e = (await readFile(entry, 'utf8')).replace(/\r/g, '');
        return /^link: false$/m.test(e) ? e : null;
      }, { what: 'link: false in the lore file' });
      await openRow(basename(file));
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      await poll(async () => (await page.locator(UI.loreMark).filter({ hasText: /^Obon$/ }).count()) === 0, { timeout: 3000, what: 'the Obon mark gone' });
      await page.locator(UI.codexRow).filter({ hasText: /^\s*Obon/ }).first().click();
      await page.locator(UI.entryLink).click();
      await poll(async () => !/^link:/m.test((await readFile(entry, 'utf8')).replace(/\r/g, '')), { what: 'link: false gone again' });
      return `codex\\lore\\${made}; 60 KB with lore linked: p50 ${t.p50.toFixed(1)} ms, p95 ${t.p95.toFixed(1)} ms; linking off: ${off.split('\n').find((l) => l.startsWith('link:'))}`;
    });

    await reopenProject();
    await page.locator(UI.tree).waitFor({ timeout: 10_000 });

    await step('M9a #33: html[data-flavour=plain], Settings has no ai-settings, invoke("ai_overview") rejects, no kalem-mcp.exe beside the plain exe', async () => {
      const flavour = await page.locator('html').getAttribute('data-flavour');
      if (flavour !== 'plain') throw new Error(`data-flavour is ${flavour}, expected plain`);
      await page.keyboard.press('Control+Comma');
      await page.locator('[data-testid="settings-sheet"]').waitFor({ timeout: 5000 });
      await page.waitForTimeout(500);
      const ai = await page.locator('[data-testid="ai-settings"]').count();
      await page.keyboard.press('Escape');
      if (ai) throw new Error('Settings shows an AI section in the plain flavour');
      expectedIpcErrors.push({ cmd: 'ai_overview', kind: undefined });
      const msg = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('ai_overview', {}).then(() => 'resolved', (e) => String(e?.message ?? e)));
      if (msg === 'resolved' || !/not found/i.test(msg)) throw new Error(`invoke("ai_overview") answered: ${msg}`);
      const built = process.env.KALEM_SMOKE_FLAVOURS ? join(process.env.KALEM_SMOKE_FLAVOURS, 'plain') : null;
      if (!built) throw new Error('KALEM_SMOKE_FLAVOURS is not set (run the smoke through e2e/real/run-smoke.sh)');
      if (!(await exists(join(built, 'kalem.exe')))) throw new Error(`${built}\\kalem.exe is missing: the folder checked is not the plain build`);
      for (const mcp of [join(built, 'kalem-mcp.exe'), join(process.env.USERPROFILE ?? '', 'kalem-dev', 'kalem-mcp.exe')]) {
        if (await exists(mcp)) throw new Error(`${mcp} exists next to the plain exe`);
      }
      return `rejected with: ${msg}; no kalem-mcp.exe in ${built}`;
    });

    await step('M9b #36: a tagged project opens as plain comments with the raw "@ai:" prefix; History reads "before applying changes" and "Applied changes"; invoke("ai_task_run") rejects', async () => {
      const tagged = { path: join(tmpdir(), `kalem-smoke-tagged-${Date.now()}`), title: `Smoke tagged ${new Date().toISOString().slice(0, 19)}` };
      const BODY = 'The ferry was {==late==}{>>@ai: The timetable says it ran on time.<<}.\n\nShe {~~waited~>stayed~~}{>>@ai: Plainer.<<} anyway.\n';
      await invoke('project_close', {}).catch(() => {});
      await invoke('project_create', { path: tagged.path, title: tagged.title });
      const root = (await invoke('binder_tree', {})).manuscript.id;
      const node = await invoke('node_create', { parent: root, kind: 'doc', title: 'Tagged', index: null, template: null });
      const doc = await invoke('doc_read', { id: node.id });
      await invoke('doc_write', { id: node.id, body: BODY, baseHash: doc.hash });
      const cp = await invoke('history_checkpoint', { reason: 'before_apply' });
      if (cp?.reason !== 'before_apply') throw new Error(`history_checkpoint(before_apply): ${JSON.stringify(cp)}`);
      await invoke('project_close', {});
      const gitDir = join(tagged.path, '.git');
      const head = await gitHead(gitDir);
      const parent = (await gitObject(gitDir, head)).body.toString('utf8');
      const lines = parent.split('\n');
      const keep = lines.filter((l) => /^(tree|author|committer) /.test(l));
      const counts = lines.filter((l) => /^Kalem-(Words|Chars|Device): /.test(l));
      const body = `${keep[0]}\nparent ${head}\n${keep.slice(1).join('\n')}\n\nApplied changes\n\nKalem-Kind: apply\n${counts.join('\n')}\nKalem-Title: Check continuity\nKalem-Origin: ai\n`;
      const raw = Buffer.concat([Buffer.from(`commit ${Buffer.byteLength(body)}\0`), Buffer.from(body)]);
      const oid = createHash('sha1').update(raw).digest('hex');
      await mkdir(join(gitDir, 'objects', oid.slice(0, 2)), { recursive: true });
      await writeFile(join(gitDir, 'objects', oid.slice(0, 2), oid.slice(2)), deflateSync(raw));
      const ref = (await readFile(join(gitDir, 'HEAD'), 'utf8')).trim();
      await writeFile(ref.startsWith('ref: ') ? join(gitDir, ...ref.slice(5).split('/')) : join(gitDir, 'HEAD'), `${oid}\n`);
      await reloadInto(tagged.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      await openRow('Tagged.md');
      await page.locator(UI.editor).first().waitFor({ timeout: 10_000 });
      const notes = page.locator('[data-testid="comment-note"][data-tag="ai"]');
      await poll(async () => (await notes.count()) === 2, { what: 'two tagged comment notes' });
      for (const n of await notes.all()) {
        const header = ((await n.locator('.nh span').textContent()) ?? '').trim();
        const text = await n.locator('[data-testid="comment-text"]').inputValue();
        const ro = await n.locator('[data-testid="comment-text"]').getAttribute('readonly');
        if (header !== 'Comment' || !text.startsWith('@ai: ') || ro !== null) throw new Error(`a tagged note reads "${header}" / "${text}" (readonly ${ro})`);
      }
      const list = await invoke('history_list', { id: null });
      if (list[0]?.kind !== 'apply' || list[0].origin !== 'ai' || !list.slice(1).some((v) => v.reason === 'before_apply')) throw new Error(`history_list: ${JSON.stringify(list.slice(0, 3))}`);
      await page.keyboard.press('Control+4');
      await page.locator(UI.historyView).waitFor({ timeout: 5000 });
      await page.locator('[data-testid="history-scope"] input[value="project"]').check();
      await page.locator('[data-testid="version-row"], [data-testid="version-day-toggle"]').first().waitFor({ timeout: 5000 });
      const appliedRow = page.locator('[data-testid="version-row"][data-kind="apply"]').first();
      if (!(await appliedRow.isVisible())) await page.locator('[data-testid="version-day-toggle"]').first().click().catch(() => {});
      await appliedRow.waitFor({ timeout: 5000 });
      const applied = await appliedRow.innerText();
      const before = await page.locator('[data-testid="version-row"][data-reason="before_apply"]').first().innerText();
      if (!applied.includes('Applied changes') || !before.includes('before applying changes')) throw new Error(`History rows: "${applied}" / "${before}"`);
      await page.screenshot({ path: join(OUT, 'smoke-tagged-history.png') });
      await page.keyboard.press('Control+1');
      expectedIpcErrors.push({ cmd: 'ai_task_run', kind: undefined });
      const msg = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('ai_task_run', { task: { kind: 'codex' }, job: 1 }).then(() => 'resolved', (e) => String(e?.message ?? e)));
      if (msg === 'resolved' || !/not found/i.test(msg)) throw new Error(`invoke("ai_task_run") answered: ${msg}`);
      await invoke('project_close', {}).catch(() => {});
      await rm(tagged.path, { recursive: true, force: true }).catch(() => {});
      await reopenProject();
      return `apply ${oid.slice(0, 8)} on ${head.slice(0, 8)}; rows "${applied.split('\n')[0]}" and "${before.split('\n')[0]}"; ai_task_run: ${msg}`;
    });

    await step('no console errors, rejected commands or error toasts', async () => {
      const expected = [...expectedIpcErrors];
      for (const e of await ipcLog()) {
        if (e.type !== 'invoke' || e.error === undefined || e.error === null) continue;
        const i = expected.findIndex((x) => x.cmd === e.cmd && x.kind === e.error?.kind);
        if (i >= 0) expected.splice(i, 1);
        else issues.push({ type: 'ipc-error', text: `${e.cmd}: ${JSON.stringify(e.error)}` });
      }
      for (const text of await page.locator('[data-testid="toast"][data-kind="error"]').allInnerTexts()) issues.push({ type: 'error-toast', text });
      if (issues.length) throw new Error(issues.map((i) => `[${i.type}] ${i.text}`).join('\n'));
    });

    await page.screenshot({ path: join(OUT, 'smoke.png') });

    if (!argv.has('--no-close')) {
      await step('closing the window flushes unsaved text, then exits', async () => {
        log = await ipcLog();
        const last = ' Typed right before closing.';
        await page.locator(`${UI.row(file.split(/[\\/]/).pop())}`).click();
        await page.locator(UI.editor).first().click();
        await page.keyboard.press('Control+End');
        await page.keyboard.type(last);
        await page.locator(UI.windowClose).click();
        await poll(async () => (await readFile(file, 'utf8')).includes(last), { timeout: 5000, what: 'the flushed text on disk' });
        await poll(async () => !kalemRunning(), { timeout: 5000, what: 'kalem.exe to exit' });
        closed = true;
      });

      await step('M3 #2: the exit made a close checkpoint holding the last typed line', async () => {
        const gitDir = join(project.path, '.git');
        const head = await gitHead(gitDir);
        const commit = (await gitObject(gitDir, head)).body.toString('utf8');
        if (!/^Kalem-Reason: close$/m.test(commit)) throw new Error(`the newest version is not a close checkpoint:\n${commit}`);
        const rel = relative(project.path, file).split(/[\\/]/).join('/');
        const text = await gitFileAt(gitDir, commit, rel);
        if (!text?.includes(' Typed right before closing.')) throw new Error(`${rel} in the close checkpoint lacks the last line:\n${text}`);
        return `${head.slice(0, 7)}… holds ${rel}`;
      });

      await step('the stats CSV has the header and a row for the new scene', async () => {
        const dir = join(project.path, '.kalem', 'stats');
        const csvs = (await readdir(dir)).filter((f) => f.endsWith('.csv'));
        if (csvs.length !== 1) throw new Error(`expected one device CSV in ${dir}, found ${JSON.stringify(csvs)}`);
        const lines = (await readFile(join(dir, csvs[0]), 'utf8')).replace(/\r/g, '').split('\n').filter(Boolean);
        if (lines[0] !== STATS_HEADER) throw new Error(`bad header: ${lines[0]}`);
        const rows = lines.slice(1).filter((l) => l.split(',')[1] === sceneId);
        const bad = lines.slice(1).filter((l) => !/^\d{4}-\d\d-\d\dT\d\d:\d\d:00[+-]\d\d:\d\d,[\w-]+,-?\d+,-?\d+$/.test(l));
        if (bad.length) throw new Error(`malformed rows: ${bad.join(' | ')}`);
        if (!rows.length) throw new Error(`no row for ${sceneId} in ${csvs[0]}:\n${lines.join('\n')}`);
        const words = rows.reduce((sum, l) => sum + Number(l.split(',')[3]), 0);
        if (words <= 0 || words > 200) throw new Error(`${sceneId} has ${words} net words in the CSV; external edits leaked in?\n${rows.join('\n')}`);
        const stray = (await walk(join(project.path, '.kalem'))).filter((f) => !/^(stats\/[\w.-]+\.csv|recovery\/.+|conflicts\/.+|names-shortlist\.yaml)$/.test(f));
        if (stray.length) throw new Error(`unexpected files in .kalem/: ${stray.join(', ')}`);
        if (issues.length) throw new Error(issues.map((i) => `[${i.type}] ${i.text}`).join('\n'));
        return `${csvs[0]}: ${lines.length - 1} rows, ${rows.length} for ${sceneId} (${words} net words)`;
      });
    }
  } catch {
    failed = true;
  } finally {
    if (page && failed && !closed) await page.screenshot({ path: join(OUT, 'smoke-failed.png') }).catch(() => {});
    if (themeCleanup) await themeCleanup().then((d) => console.log(`  (theme cleanup after a failure: ${d})`), (e) => console.log(`  (theme cleanup after a failure failed: ${e?.message ?? e})`));
    if (page && !closed) log = await ipcLog().catch(() => log);
    const exe = join(process.env.USERPROFILE ?? '', 'kalem-dev', 'kalem.exe');
    const exeBytes = await stat(exe).then((x) => x.size, () => null);
    const report = { ok: !failed, flavour: FLAVOUR, port: PORT, project, exe: { path: exe, bytes: exeBytes }, userAgent, epub: m6aEpub, startup: startupRecord, steps, issues, ipcLog: log };
    await writeFile(join(OUT, 'report.json'), JSON.stringify(report, null, 2));
    if (project && !failed && !argv.has('--keep')) {
      if (!closed) await invoke('project_close', {}).catch(() => {});
      await rm(project.path, { recursive: true, force: true }).catch(() => {});
    }
    await browser.close().catch(() => {});
  }

  const manuals = steps.filter((s) => s.manual);
  console.log(`\nSTEPS: ${failed ? 'FAIL' : 'PASS'}  (${steps.filter((s) => s.ok && !s.manual).length}/${steps.length} steps${manuals.length ? `, ${manuals.length} MANUAL` : ''})`);
  for (const m of manuals) console.log(`  MANUAL: ${m.name}: ${m.detail}`);
  if (failed && project) console.log(`temp project kept at ${project.path}`);
  if (issues.length) console.log(`console issues:\n${issues.map((i) => `  [${i.type}] ${i.text}`).join('\n')}`);
  const tail = (closed ? log : await ipcLogSafe()).slice(-15);
  if (failed && tail.length) console.log(`IPC log tail:\n${tail.map((e) => `  ${e.cmd} ${e.error !== undefined ? '✗' : '→'}`).join('\n')}`);
  return failed ? 1 : 0;
}

const AI_UI = {
  settings: '[data-testid="settings-sheet"]',
  aiSettings: '[data-testid="ai-settings"]',
  aiTab: '[data-testid="settings-tab-ai"]',
  modelSelect: '[data-testid="ai-model-select"]',
  test: '[data-testid="ai-test"]',
  testOk: '[data-testid="ai-test-result"][data-state="ok"]',
  memStatus: '[data-testid="ai-memory-status"]',
  memBuild: '[data-testid="ai-memory-build"]',
  sheet: '[data-testid="ai-memory-sheet"]',
  start: '[data-testid="ai-memory-start"]',
  close: '[data-testid="ai-memory-close"]',
  resultDone: '[data-testid="ai-memory-result"][data-state="done"]',
  consent: '[data-testid="ai-consent"]',
};
const AI_TOOLS = ['list_scenes', 'read_scene', 'search', 'list_codex', 'read_codex', 'read_memory', 'outline', 'stats'];

async function scanFor(dirs, needle, cap = 40 * 1024 * 1024) {
  const hits = [];
  let files = 0;
  const visit = async (dir) => {
    let entries;
    try {
      entries = await readdir(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const e of entries) {
      const f = join(dir, e.name);
      if (e.isDirectory()) await visit(f);
      else if (e.isFile()) {
        try {
          const st = await stat(f);
          if (st.size > cap) continue;
          files++;
          if ((await readFile(f)).includes(needle)) hits.push(f);
        } catch {
        }
      }
    }
  };
  for (const d of dirs) await visit(d);
  return { hits, files };
}

async function projectHashes(root) {
  const out = {};
  for (const rel of await walk(root)) {
    const norm = rel.split(/[\\/]/).join('/');
    if (/^(\.git\/|\.kalem\/(stats|recovery)\/)/.test(norm)) continue;
    let v = createHash('sha256').update(await readFile(join(root, rel))).digest('hex');
    if (norm.startsWith('.kalem/ai/')) v += ` @${(await stat(join(root, rel))).mtimeMs}`;
    out[norm] = v;
  }
  return out;
}

function fakeOllama() {
  const state = { tags: 0, chats: 0, other: 0, ids: [], queue: [], v1: 0, auth: null };
  const server = createServer((req, res) => {
    if (req.method === 'GET' && req.url === '/api/tags') {
      state.tags++;
      res.setHeader('content-type', 'application/json');
      return res.end(JSON.stringify({ models: [{ name: 'smoke-model' }] }));
    }
    if (req.method === 'GET' && req.url === '/v1/models') {
      state.v1++;
      state.auth = req.headers.authorization ?? null;
      res.setHeader('content-type', 'application/json');
      return res.end(JSON.stringify({ object: 'list', data: [{ id: 'smoke-endpoint-model', object: 'model' }] }));
    }
    if (req.method === 'POST' && req.url === '/v1/chat/completions') {
      req.resume();
      req.on('end', () => {
        state.v1++;
        state.auth = req.headers.authorization ?? null;
        res.setHeader('content-type', 'text/event-stream');
        res.write(`data: ${JSON.stringify({ choices: [{ delta: { content: 'OK' }, finish_reason: 'stop' }] })}\n\n`);
        res.end('data: [DONE]\n\n');
      });
      return;
    }
    if (req.method === 'POST' && req.url === '/api/chat') {
      let body = '';
      req.on('data', (c) => (body += c));
      req.on('end', () => {
        state.chats++;
        const queued = state.queue.length ? state.queue.shift() : null;
        const id = queued === null ? /Scene id: ([0-9a-z]{8})/.exec(body)?.[1] : undefined;
        const reply = queued ?? (id ? JSON.stringify({ summary: `Smoke summary for ${id}`, who: [], where: [], when: '', changes: [] }) : 'OK');
        if (id) state.ids.push(id);
        res.setHeader('content-type', 'application/x-ndjson');
        const third = Math.ceil(reply.length / 3);
        for (let i = 0; i < reply.length; i += third) res.write(JSON.stringify({ model: 'smoke-model', message: { role: 'assistant', content: reply.slice(i, i + third) }, done: false }) + '\n');
        res.end(JSON.stringify({ model: 'smoke-model', message: { role: 'assistant', content: '' }, done: true, prompt_eval_count: 10, eval_count: 5 }) + '\n');
      });
      return;
    }
    state.other++;
    res.statusCode = 404;
    res.end();
  });
  return new Promise((ok) => server.listen(0, '127.0.0.1', () => ok({ state, port: server.address().port, close: () => new Promise((r) => server.close(r)) })));
}

function mcpSession(exe, args) {
  const child = spawn(exe, args, { stdio: ['pipe', 'pipe', 'pipe'] });
  const pending = new Map();
  let buf = '';
  let stderr = '';
  const stray = [];
  child.stdout.on('data', (d) => {
    buf += String(d);
    for (let i = buf.indexOf('\n'); i >= 0; i = buf.indexOf('\n')) {
      const line = buf.slice(0, i).replace(/\r$/, '');
      buf = buf.slice(i + 1);
      if (!line.trim()) continue;
      try {
        const msg = JSON.parse(line);
        if (msg.id !== undefined && pending.has(msg.id)) pending.get(msg.id)(msg);
        else stray.push(line);
      } catch {
        stray.push(line);
      }
    }
  });
  child.stderr.on('data', (d) => (stderr += String(d)));
  let next = 1;
  return {
    stray,
    stderr: () => stderr,
    exited: new Promise((r) => child.on('exit', (code) => r(code))),
    request(method, params) {
      const id = next++;
      const answer = new Promise((ok, fail) => {
        const t = setTimeout(() => fail(new Error(`kalem-mcp: no answer to ${method} in 10 s`)), 10_000);
        pending.set(id, (m) => (clearTimeout(t), ok(m)));
      });
      child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n');
      return answer;
    },
    notify: (method, params) => child.stdin.write(JSON.stringify({ jsonrpc: '2.0', method, params }) + '\n'),
    end: () => {
      child.stdin.end();
      setTimeout(() => child.kill(), 3000).unref();
    },
  };
}

async function mainAi(browser, pages) {
  let failed = false;
  let project = null;
  let log = [];
  let fake = null;
  let keyCleared = true;
  const user = process.env.USERPROFILE ?? '';
  const mcpExe = join(user, 'kalem-dev', 'kalem-mcp.exe');
  try {
    await step('find the app page', async () => {
      page = pages.find((p) => /^(https?:\/\/tauri\.localhost|tauri:\/\/localhost|http:\/\/127\.0\.0\.1:5173)/.test(p.url())) ?? pages[0];
      if (!page) throw new Error('no page in the WebView2 browser');
      watch(page);
      const flavour = await page.locator('html').getAttribute('data-flavour');
      if (flavour !== 'ai') throw new Error(`data-flavour is ${flavour}: this is not the AI flavour's dev copy (scripts/run-win.sh --flavour ai)`);
      return page.url();
    });

    await step('M10 #29: the alpha note dismissed if present; updates disabled (profile), flavour ai', async () => {
      const note = page.locator('[data-testid="alpha-note-ok"]');
      if ((await note.count()) > 0) await note.click();
      const st = await invoke('update_status', {});
      if (st.state !== 'disabled' || st.disabled !== 'profile' || st.flavour !== 'ai') throw new Error(`update_status: ${JSON.stringify(st)}`);
      return `${st.version}, ${st.flavour}, disabled: ${st.disabled}`;
    });

    project = { path: join(tmpdir(), `kalem-smoke-ai-${Date.now()}`), title: `Smoke AI ${new Date().toISOString().slice(0, 19)}` };
    const scenes = [];
    await step('open/create the smoke project: three scenes (raw IPC), opened from Recent', async () => {
      await invoke('project_close', {}).catch(() => {});
      const snap = await invoke('project_create', { path: project.path, title: project.title });
      const root = (await invoke('binder_tree', {})).manuscript.id;
      for (const [title, text] of [['Pagi', 'Mara waits on the platform.'], ['Siang', 'The ferry does not come.'], ['Malam', 'Kai writes a letter by lamplight.']]) {
        const node = await invoke('node_create', { parent: root, kind: 'doc', title, index: null, template: null });
        const doc = await invoke('doc_read', { id: node.id });
        await invoke('doc_write', { id: node.id, body: `${text}\n`, baseHash: doc.hash });
        scenes.push({ id: node.id, title });
      }
      await reloadInto(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      return `${snap.project.root}: ${scenes.map((x) => x.id).join(', ')}`;
    });

    await step('M9a #32: Settings opens and shows Settings › AI (smoke-ai-settings.png)', async () => {
      await page.keyboard.press('Control+Comma');
      await page.locator(AI_UI.settings).waitFor({ timeout: 5000 });
      await page.locator(AI_UI.aiTab).click();
      await page.locator(AI_UI.aiSettings).waitFor({ timeout: 5000 });
      await page.locator(AI_UI.aiSettings).scrollIntoViewIfNeeded();
      await page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity));
      await page.screenshot({ path: join(OUT, 'smoke-ai-settings.png') });
      const rows = await page.locator('[data-testid="ai-provider"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-provider')));
      if (rows.join(',') !== 'anthropic,openai,gemini,openrouter,chatgpt,ollama,custom') throw new Error(`provider rows: ${rows.join(',')}`);
    });

    await step('M9a #32: ai_key_set (raw) puts a Windows credential holding "kalem-ai-dev" and the canary in no file; ai_key_clear removes it', async () => {
      const canary = `sk-smoke-${randomBytes(12).toString('hex')}`;
      const cred = () => execFileSync('cmdkey.exe', ['/list'], { encoding: 'utf8' }).split(/\r?\n/).filter((l) => l.includes('kalem-ai-dev'));
      const before = cred();
      keyCleared = false;
      const status = await invoke('ai_key_set', { provider: 'anthropic', key: canary });
      if (!status.connected) throw new Error(`ai_key_set answered ${JSON.stringify(status)}`);
      const listed = cred();
      if (listed.length <= before.length) throw new Error(`cmdkey /list holds no new "kalem-ai-dev" credential (${before.length} before, ${listed.length} after)`);
      if (JSON.stringify(status).includes(canary)) throw new Error('the answer holds the key');
      const local = join(process.env.LOCALAPPDATA ?? '', 'ink.kalem', 'profiles', 'dev');
      const roaming = join(process.env.APPDATA ?? '', 'ink.kalem');
      const scan = await scanFor([local, roaming, project.path], Buffer.from(canary));
      if (scan.hits.length) throw new Error(`the canary is in: ${scan.hits.join(', ')}`);
      if (!scan.files) throw new Error('the scan saw no files');
      if ((await ipcLog()).some((e) => JSON.stringify(e.result ?? null).includes(canary) || JSON.stringify(e.error ?? null).includes(canary))) throw new Error('an IPC answer holds the key');
      const cleared = await invoke('ai_key_clear', { provider: 'anthropic' });
      keyCleared = true;
      if (cleared.connected) throw new Error(`ai_key_clear answered ${JSON.stringify(cleared)}`);
      const after = cred();
      if (after.length >= listed.length) throw new Error(`cmdkey /list still lists the credential (${after.length} entries)`);
      return `credential added (${before.length} → ${listed.length} entries) and removed (${after.length}); ${scan.files} files scanned, no canary`;
    });

    fake = await fakeOllama();
    await step('M9a #32: a fake Ollama on 127.0.0.1 as the endpoint: ai_models lists smoke-model; chosen in the UI, Test connection is ok (smoke-ai-test.png)', async () => {
      const o = await invoke('ai_settings_set', { patch: { ollama_endpoint: `http://127.0.0.1:${fake.port}` } });
      if (o.providers.find((p) => p.id === 'ollama')?.endpoint !== `http://127.0.0.1:${fake.port}`) throw new Error(`endpoint not saved: ${JSON.stringify(o.providers[5])}`);
      const list = await invoke('ai_models', { provider: 'ollama', refresh: true });
      if (!list.models.some((m) => m.id === 'smoke-model' && m.source === 'provider')) throw new Error(`ai_models: ${JSON.stringify(list)}`);
      await reloadInto(project.title);
      await page.locator(UI.tree).waitFor({ timeout: 10_000 });
      await page.keyboard.press('Control+Comma');
      await page.locator(AI_UI.aiTab).click();
      await page.locator(AI_UI.aiSettings).waitFor({ timeout: 5000 });
      await page.locator(AI_UI.modelSelect).scrollIntoViewIfNeeded();
      await page.locator(AI_UI.modelSelect).click();
      await page.getByRole('option', { name: /smoke-model/ }).first().click();
      await poll(async () => (await invoke('ai_overview', {})).model?.model === 'smoke-model', { what: 'the chosen model smoke-model in ai_overview' });
      await page.locator(AI_UI.test).click();
      await page.locator(AI_UI.testOk).waitFor({ timeout: 15_000 });
      await page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity));
      await page.screenshot({ path: join(OUT, 'smoke-ai-test.png') });
      return `${fake.state.tags} /api/tags, ${fake.state.chats} /api/chat so far`;
    });

    await step('§14 #40: your own endpoint at the fake server’s /v1: a 1,280-character key in Windows Credential Manager (in no file), its list, Test connection, then removed with its key', async () => {
      const cred = () => execFileSync('cmdkey.exe', ['/list'], { encoding: 'utf8' }).split(/\r?\n/).filter((l) => l.includes('kalem-ai-dev'));
      const before = cred();
      const was = (await invoke('ai_overview', {})).model;
      const o = await invoke('ai_settings_set', { patch: { set_endpoint: { name: 'Smoke server', base_url: `http://127.0.0.1:${fake.port}/v1`, format: 'openai_chat' } } });
      const row = o.providers.find((p) => p.id === 'custom');
      if (!row?.connected || row.cloud || row.request_url !== `http://127.0.0.1:${fake.port}/v1/chat/completions`) throw new Error(`endpoint row: ${JSON.stringify(row)}`);
      const key = `sk-${randomBytes(640).toString('hex')}`.slice(0, 1280);
      const status = await invoke('ai_key_set', { provider: 'custom', key });
      if (!status.key_saved) throw new Error(`ai_key_set answered ${JSON.stringify(status)}`);
      if (cred().length <= before.length) throw new Error('no new "kalem-ai-dev" credential for the endpoint key');
      const local = join(process.env.LOCALAPPDATA ?? '', 'ink.kalem', 'profiles', 'dev');
      const scan = await scanFor([local, project.path], Buffer.from(key));
      if (scan.hits.length) throw new Error(`the key is in: ${scan.hits.join(', ')}`);
      const list = await invoke('ai_models', { provider: 'custom', refresh: true });
      if (!list.models.some((m) => m.id === 'smoke-endpoint-model')) throw new Error(`ai_models: ${JSON.stringify(list)}`);
      if (fake.state.auth !== `Bearer ${key}`) throw new Error('the list request did not carry the key as a Bearer token');
      const test = await invoke('ai_test', { model: { provider: 'custom', model: 'smoke-endpoint-model' } });
      if (test.kind !== 'ok') throw new Error(`ai_test: ${JSON.stringify(test)}`);
      await invoke('ai_settings_set', { patch: { remove_endpoint: true } });
      if (cred().length !== before.length) throw new Error('the endpoint key is still in Credential Manager after Remove endpoint');
      if (was) await invoke('ai_settings_set', { patch: { model: was } });
      return `${fake.state.v1} /v1 requests; key stored and removed; Test connection ok`;
    });

    const memDir = join(project.path, '.kalem', 'ai', 'scenes');
    let chatsAfterBuild = 0;
    await step('M9a #32: Build story memory through the sheet (no consent, local): one file per scene with the fake summary, all built (smoke-ai-memory.png)', async () => {
      const chats0 = fake.state.chats;
      await page.locator(AI_UI.memBuild).scrollIntoViewIfNeeded();
      await page.locator(AI_UI.memBuild).click();
      await page.locator(AI_UI.sheet).waitFor({ timeout: 5000 });
      await page.locator(AI_UI.start).click();
      if (await page.locator(AI_UI.consent).count()) throw new Error('a consent sheet appeared for a loopback Ollama');
      await page.locator(AI_UI.resultDone).waitFor({ timeout: 30_000 });
      await page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity));
      await page.screenshot({ path: join(OUT, 'smoke-ai-memory.png') });
      for (const sc of scenes) {
        const m = JSON.parse(await readFile(join(memDir, `${sc.id}.json`), 'utf8'));
        if (m.summary !== `Smoke summary for ${sc.id}`) throw new Error(`${sc.id}.json: summary "${m.summary}"`);
        if (m.provider !== 'ollama' || m.model !== 'smoke-model') throw new Error(`${sc.id}.json: ${m.provider}/${m.model}`);
      }
      const st = await invoke('ai_memory_status', {});
      if (st.built !== scenes.length || st.scenes !== scenes.length || st.stale !== 0) throw new Error(`status ${JSON.stringify(st)}`);
      chatsAfterBuild = fake.state.chats;
      if (chatsAfterBuild - chats0 !== scenes.length) throw new Error(`${chatsAfterBuild - chats0} /api/chat requests for ${scenes.length} scenes`);
      await page.locator(AI_UI.close).click();
      await page.locator(AI_UI.sheet).waitFor({ state: 'detached', timeout: 5000 });
      return `${scenes.length} files, ${chatsAfterBuild - chats0} requests`;
    });

    await step('M9a #32: one scene typed into goes stale (1); a stale build sends exactly one /api/chat', async () => {
      await page.keyboard.press('Escape');
      await page.locator(AI_UI.settings).waitFor({ state: 'detached', timeout: 5000 });
      await openRow(`Siang.md`);
      await page.locator(UI.editor).first().click();
      await page.keyboard.press('Control+End');
      await page.keyboard.type(' A new sentence.', { delay: 15 });
      const siang = join(project.path, 'manuscript', 'Siang.md');
      await poll(async () => (await readFile(siang, 'utf8')).includes('A new sentence.'), { what: 'the typed text on disk' });
      await poll(async () => (await invoke('ai_memory_status', {})).stale === 1, { what: 'ai_memory_status stale 1' });
      await page.keyboard.press('Control+Comma');
      await page.locator(AI_UI.aiTab).click();
      await page.locator(AI_UI.memBuild).scrollIntoViewIfNeeded();
      await page.locator(AI_UI.memBuild).click();
      await page.locator(AI_UI.sheet).waitFor({ timeout: 5000 });
      await page.locator(AI_UI.start).click();
      await page.locator(AI_UI.resultDone).waitFor({ timeout: 30_000 });
      const sent = fake.state.chats - chatsAfterBuild;
      if (sent !== 1) throw new Error(`the stale build sent ${sent} /api/chat requests, expected exactly 1`);
      const st = await invoke('ai_memory_status', {});
      if (st.stale !== 0 || st.built !== scenes.length) throw new Error(`status after the stale build: ${JSON.stringify(st)}`);
      await page.locator(AI_UI.close).click();
      await page.keyboard.press('Escape');
      chatsAfterBuild = fake.state.chats;
    });

    await step('M9a #32: kalem-mcp.exe over stdio while Kalem is open: initialize, tools/list (8), list_scenes, read_memory; the fake server saw nothing; no project file changed', async () => {
      if (!(await exists(mcpExe))) throw new Error(`${mcpExe} is missing: scripts/run-win.sh --flavour ai copies it`);
      const noArgs = spawn(mcpExe, [], { stdio: 'ignore' });
      const code = await new Promise((r) => noArgs.on('exit', r));
      if (code !== 2) throw new Error(`kalem-mcp.exe without arguments exited ${code}, expected 2`);
      const before = await projectHashes(project.path);
      const memoryFiles = Object.keys(before).filter((k) => k.startsWith('.kalem/ai/scenes/')).length;
      if (memoryFiles === 0) throw new Error('no .kalem/ai/scenes/ file to watch: the memory build step should have made them');
      const seen = { ...fake.state, ids: fake.state.ids.length };
      const mcp = mcpSession(mcpExe, [project.path]);
      try {
        const init = await mcp.request('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'smoke', version: '0' } });
        if (init.result?.serverInfo?.name !== 'kalem') throw new Error(`initialize: ${JSON.stringify(init)}`);
        mcp.notify('notifications/initialized');
        const tools = await mcp.request('tools/list', {});
        const names = (tools.result?.tools ?? []).map((t) => t.name).sort();
        if (names.join() !== [...AI_TOOLS].sort().join()) throw new Error(`tools/list: ${names.join(', ')}`);
        const listed = await mcp.request('tools/call', { name: 'list_scenes', arguments: {} });
        const rows = JSON.parse(listed.result?.content?.[0]?.text ?? 'null');
        const titles = (rows ?? []).map((r) => r.title).sort();
        if (titles.join() !== scenes.map((x) => x.title).sort().join()) throw new Error(`list_scenes: ${JSON.stringify(titles)}`);
        const read = await mcp.request('tools/call', { name: 'read_memory', arguments: { scene_id: scenes[0].id } });
        const mem = JSON.parse(read.result?.content?.[0]?.text ?? 'null');
        if (!String(mem?.summary).startsWith('Smoke summary for')) throw new Error(`read_memory: ${JSON.stringify(read)}`);
        if (mcp.stray.length) throw new Error(`stdout carried non-JSON-RPC lines: ${mcp.stray.join(' | ')}`);
      } finally {
        mcp.end();
      }
      await mcp.exited;
      const now = { ...fake.state, ids: fake.state.ids.length };
      const moved = Object.keys(seen).filter((k) => seen[k] !== now[k]);
      if (moved.length) throw new Error(`the fake Ollama saw requests during the MCP session: ${moved.map((k) => `${k} ${seen[k]} → ${now[k]}`).join(', ')}`);
      const after = await projectHashes(project.path);
      const changed = Object.keys({ ...before, ...after }).filter((k) => before[k] !== after[k]);
      if (changed.length) throw new Error(`project files changed during the MCP session: ${changed.join(', ')}`);
      return `${Object.keys(before).length} project files unchanged (${memoryFiles} memory files, their times too); the fake saw nothing; 8 tools`;
    });

    const commitMessage = (gitDir, oid) => {
      const path = join(gitDir, 'objects', oid.slice(0, 2), oid.slice(2)).replace(/'/g, "''");
      const ps =
        `$b = [IO.File]::ReadAllBytes('${path}'); $m = New-Object IO.MemoryStream(,$b); $m.Position = 2; ` +
        `$d = New-Object IO.Compression.DeflateStream($m, [IO.Compression.CompressionMode]::Decompress); ` +
        `$r = New-Object IO.StreamReader($d, [Text.Encoding]::UTF8); $t = $r.ReadToEnd(); $t.Substring($t.IndexOf([char]0) + 1)`;
      return execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', ps], { encoding: 'utf8' });
    };
    const openTaskFromMenu = async (item) => {
      await page.locator('[data-testid="ai-tile"]').click();
      await page.locator('[data-testid="ai-home"]').waitFor({ timeout: 5000 });
      await page.locator(`[data-testid="ai-home-${item.slice(3)}"]`).click();
      await page.locator('[data-testid="ai-panel"][data-view="task"]').waitFor({ timeout: 5000 });
      await page.locator('[data-testid="ai-send-tokens"]').waitFor({ timeout: 10_000 });
    };
    const panelResult = async (state) => {
      await page.locator(`[data-testid="ai-result"][data-state="${state}"]`).waitFor({ timeout: 30_000 });
    };

    await step('M9b #35: continuity on "Pagi" adds an AI note on its quote: one /api/chat, the note in the file and in the margin (smoke-ai-continuity.png)', async () => {
      await openRow('Pagi.md');
      await page.locator(UI.editor).first().click();
      const chats0 = fake.state.chats;
      fake.state.queue.push(JSON.stringify([{ quote: 'waits on the platform', problem: 'Kai said the platform closed at dusk.', entries: [] }]));
      await openTaskFromMenu('ai-continuity');
      if (await page.locator('[data-testid="ai-send-cost"][data-kind="local"]').count() !== 1) throw new Error('the estimate does not say "local"');
      await page.locator('[data-testid="ai-panel-go"]').click();
      if (await page.locator(AI_UI.consent).count()) throw new Error('a consent sheet appeared for a loopback Ollama');
      await panelResult('done');
      const pagi = join(project.path, 'manuscript', 'Pagi.md');
      const want = '{==waits on the platform==}{>>@ai: Kai said the platform closed at dusk.<<}';
      await poll(async () => (await readFile(pagi, 'utf8')).includes(want), { what: 'the AI note in Pagi.md' });
      await page.locator('[data-testid="comment-note"][data-tag="ai"]').first().waitFor({ timeout: 5000 });
      const label = await page.locator('[data-testid="comment-note"][data-tag="ai"] .nh span').first().textContent();
      if (label?.trim() !== 'AI note') throw new Error(`the note's header reads "${label}"`);
      if (fake.state.chats - chats0 !== 1) throw new Error(`${fake.state.chats - chats0} /api/chat requests, expected 1`);
      await page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity));
      await page.screenshot({ path: join(OUT, 'smoke-ai-continuity.png') });
      await page.locator('[data-testid="ai-panel-close"]').click();
      return `${want} written; header "${label.trim()}"`;
    });

    await step('M9b #35: a proposed edit on "Siang", accepted in the bar: an Apply version in History whose commit has Kalem-Origin: ai (read by PowerShell)', async () => {
      await openRow('Siang.md');
      await page.locator(UI.editor).first().click();
      fake.state.queue.push(JSON.stringify([{ old: 'The ferry does not come', new: 'No ferry comes', why: 'Shorter.' }]));
      await openTaskFromMenu('ai-edit');
      await page.locator('[data-testid="ai-panel-go"]').click();
      await panelResult('done');
      const siang = join(project.path, 'manuscript', 'Siang.md');
      await poll(async () => (await readFile(siang, 'utf8')).includes('{~~The ferry does not come~>No ferry comes~~}{>>@ai: Shorter.<<}'), { what: 'the suggestion in Siang.md' });
      await page.locator('[data-testid="ai-panel-close"]').click();
      const at = await page.evaluate(() => {
        const el = document.querySelector('[data-testid="editor-host"] .cm-content');
        const view = el?.cmTile?.root?.view;
        const doc = view.state.sliceDoc();
        const i = doc.indexOf('No ferry comes') + 2;
        view.focus();
        view.dispatch({ selection: { anchor: i } });
        return i;
      });
      await page.locator('[data-testid="suggestion-bar"]').waitFor({ timeout: 5000 });
      await page.locator('[data-testid="suggestion-accept"]').click();
      await poll(async () => {
        const t = await readFile(siang, 'utf8');
        return t.includes('No ferry comes') && !t.includes('{~~') && !t.includes('@ai:');
      }, { what: 'the accepted text, no follower, in Siang.md' });
      const [v] = await invoke('history_list', { id: null });
      if (v?.kind !== 'apply' || v.origin !== 'ai' || v.title !== 'Accepted AI suggestion') throw new Error(`the newest version: ${JSON.stringify(v)}`);
      const gitDir = join(project.path, '.git');
      const message = commitMessage(gitDir, await gitHead(gitDir));
      if (!/^Kalem-Kind: apply$/m.test(message) || !/^Kalem-Origin: ai$/m.test(message)) throw new Error(`the HEAD commit's trailers:\n${message}`);
      await page.keyboard.press('Control+4');
      await page.locator(UI.historyView).waitFor({ timeout: 5000 });
      const applied = page.locator('[data-testid="version-row"][data-kind="apply"]').first();
      await page.locator('[data-testid="version-row"], [data-testid="version-day-toggle"]').first().waitFor({ timeout: 5000 });
      if (!(await applied.isVisible())) await page.locator('[data-testid="version-day-toggle"]').first().click().catch(() => {});
      const rows = await applied.waitFor({ timeout: 5000 }).then(() => 1, () => 0);
      await page.keyboard.press('Control+1');
      if (!rows) throw new Error('History shows no "Applied changes" row');
      return `caret at ${at}; HEAD: ${message.split('\n').filter((l) => l.startsWith('Kalem-')).join(', ')}; ${rows} apply rows`;
    });

    await step('M9b #35: Ask your manuscript: Ctrl+Shift+A, a question, Enter; its cite opens "Malam" with the quote selected', async () => {
      await openRow('Pagi.md');
      await page.locator(UI.editor).first().click();
      fake.state.queue.push('Kai writes by lamplight [S3 "writes a letter by lamplight"].');
      await page.keyboard.press('Control+Shift+A');
      await page.locator('[data-testid="ai-ask-input"]').waitFor({ timeout: 5000 });
      await page.locator('[data-testid="ai-ask-input"]').fill('Who writes a letter?');
      await page.locator('[data-testid="ai-send-tokens"]').waitFor({ timeout: 10_000 });
      await page.locator('[data-testid="ai-ask-input"]').press('Enter');
      const cite = page.locator('[data-testid="ai-ask-cite"][data-found="true"]');
      await cite.first().waitFor({ timeout: 30_000 });
      await cite.first().click();
      await poll(async () => (await page.locator('[data-testid="scene-title"]').first().innerText().catch(() => '')).trim() === 'Malam', { what: 'the scene Malam open' });
      const sel = await page.evaluate(() => {
        const view = document.querySelector('[data-testid="editor-host"] .cm-content')?.cmTile?.root?.view;
        const s = view.state.selection.main;
        return view.state.sliceDoc(s.from, s.to);
      });
      if (sel !== 'writes a letter by lamplight') throw new Error(`the selection is "${sel}"`);
      await page.locator('[data-testid="ai-panel-close"]').click().catch(() => {});
      return `selected "${sel}"`;
    });

    await step('no console errors, rejected commands or error toasts', async () => {
      const expected = [...expectedIpcErrors];
      for (const e of await ipcLog()) {
        if (e.type !== 'invoke' || e.error === undefined || e.error === null) continue;
        const i = expected.findIndex((x) => x.cmd === e.cmd && x.kind === e.error?.kind);
        if (i >= 0) expected.splice(i, 1);
        else issues.push({ type: 'ipc-error', text: `${e.cmd}: ${JSON.stringify(e.error)}` });
      }
      for (const text of await page.locator('[data-testid="toast"][data-kind="error"]').allInnerTexts()) issues.push({ type: 'error-toast', text });
      if (issues.length) throw new Error(issues.map((i) => `[${i.type}] ${i.text}`).join('\n'));
    });
    await page.screenshot({ path: join(OUT, 'smoke.png') });
  } catch {
    failed = true;
  } finally {
    if (page && failed) await page.screenshot({ path: join(OUT, 'smoke-failed.png') }).catch(() => {});
    if (!keyCleared) await invoke('ai_key_clear', { provider: 'anthropic' }).catch(() => {});
    await invoke('ai_settings_set', { patch: { ollama_endpoint: 'http://127.0.0.1:11434' } }).catch(() => {});
    if (fake) await fake.close().catch(() => {});
    if (page) log = await ipcLog().catch(() => log);
    const exe = join(user, 'kalem-dev', 'kalem.exe');
    const exeBytes = await stat(exe).then((x) => x.size, () => null);
    const mcpBytes = await stat(mcpExe).then((x) => x.size, () => null);
    const report = { ok: !failed, flavour: 'ai', port: PORT, project, exe: { path: exe, bytes: exeBytes }, mcp: { path: mcpExe, bytes: mcpBytes }, fakeOllama: fake?.state ?? null, userAgent: null, steps, issues, ipcLog: log };
    await writeFile(join(OUT, 'report.json'), JSON.stringify(report, null, 2));
    if (project && !failed && !argv.has('--keep')) {
      await invoke('project_close', {}).catch(() => {});
      await rm(project.path, { recursive: true, force: true }).catch(() => {});
    }
    await browser.close().catch(() => {});
  }
  console.log(`\nSTEPS: ${failed ? 'FAIL' : 'PASS'}  (${steps.filter((s) => s.ok && !s.manual).length}/${steps.length} steps)`);
  if (failed && project) console.log(`temp project kept at ${project.path}`);
  if (issues.length) console.log(`console issues:\n${issues.map((i) => `  [${i.type}] ${i.text}`).join('\n')}`);
  return failed ? 1 : 0;
}

async function ipcLog() {
  const dev = await page.evaluate(() => window.__kalemIpcLog ?? null).catch(() => null);
  return dev ?? netLog;
}

async function ipcLogSafe() {
  return page ? ipcLog().catch(() => netLog) : netLog;
}

main().then(
  (code) => process.exit(code),
  (e) => {
    console.error(e);
    process.exit(1);
  },
);
