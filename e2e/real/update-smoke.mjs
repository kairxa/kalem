import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, readdirSync, rmSync, writeFileSync, mkdirSync, copyFileSync, cpSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium } from 'playwright-core';

const argv = process.argv.slice(2);
const arg = (k, d) => {
  const i = argv.indexOf(k);
  return i >= 0 ? argv[i + 1] : d;
};
const DIR = arg('--dir');
const FLAVOUR = arg('--flavour', 'plain');
const OUT = arg('--out', join(process.cwd(), 'out-update'));
const PORT = 9333;
const FIRST_CHECK_MS = 10_000;
const BEFORE_FIRST_CHECK_MS = Math.floor(FIRST_CHECK_MS / 2);
const V1 = '0.0.1-updatetest.1';
const V2 = '0.0.1-updatetest.2';
const LOCAL = process.env.LOCALAPPDATA;
const INSTALL = join(LOCAL, 'Kalem Update Test');
const EXE = join(INSTALL, 'kalem.exe');
const MCP = join(INSTALL, 'kalem-mcp.exe');
const USER_EXE = join(LOCAL, 'Kalem', 'kalem.exe');
const SERVE = join(DIR, FLAVOUR, 'serve');
const LOG = join(DIR, FLAVOUR, 'requests.jsonl');
const setup = (v) => join(DIR, FLAVOUR, `${FLAVOUR === 'ai' ? 'kalem-ai' : 'kalem'}_${v}_x64-setup.exe`);
const manifest = FLAVOUR === 'ai' ? 'alpha-ai.json' : 'alpha.json';

const steps = [];
let page;
let browser;
let server;
const sha = (f) => (existsSync(f) ? createHash('sha256').update(readFileSync(f)).digest('hex') : null);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const requests = () => (existsSync(LOG) ? readFileSync(LOG, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)) : []);
const tempListing = () => new Set(readdirSync(tmpdir()));

async function step(name, fn) {
  const t0 = Date.now();
  try {
    const detail = await fn();
    steps.push({ name, ok: true, ms: Date.now() - t0, detail });
    console.log(`  PASS  ${name} (${Date.now() - t0} ms)${detail ? `: ${detail}` : ''}`);
  } catch (e) {
    steps.push({ name, ok: false, ms: Date.now() - t0, error: String(e?.message ?? e) });
    console.log(`  FAIL  ${name}: ${e?.message ?? e}`);
    await page?.screenshot({ path: join(OUT, `update-${FLAVOUR}-failed.png`) }).catch(() => {});
    throw e;
  }
}

async function poll(fn, { timeout = 15_000, every = 250, what = 'condition' } = {}) {
  const end = Date.now() + timeout;
  for (;;) {
    const v = await fn().catch(() => undefined);
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await sleep(every);
  }
}

function serve(variant) {
  rmSync(SERVE, { recursive: true, force: true });
  mkdirSync(SERVE, { recursive: true });
  if (variant) cpSync(join(DIR, FLAVOUR, `serve-${variant}`), SERVE, { recursive: true });
}

function kill() {
  spawnSync('powershell.exe', ['-NoProfile', '-Command', `Get-Process kalem,kalem-mcp -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '${INSTALL.replace(/'/g, "''")}*' } | Stop-Process -Force`]);
}

let launchedAt = 0;

async function launch() {
  launchedAt = Date.now();
  spawn(EXE, [], { detached: true, stdio: 'ignore' }).unref();
  return attach();
}

async function attach() {
  browser = await poll(() => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`, { timeout: 3000 }), { timeout: 40_000, what: `CDP on ${PORT}` });
  page = await poll(async () => browser.contexts().flatMap((c) => c.pages())[0], { what: 'a page' });
  await page.locator('[data-testid="app"]').waitFor({ timeout: 20_000 });
  return page;
}

async function restartApp() {
  await browser?.close().catch(() => {});
  kill();
  await sleep(1500);
  await launch();
}

const status = () => page.evaluate(() => window.__TAURI_INTERNALS__.invoke('update_status', {}));
const invoke = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);

async function openSettings() {
  await page.keyboard.press('Control+,');
  await page.locator('[data-testid="settings-tab-about"]').click({ timeout: 5000 });
  await page.locator('[data-testid="settings-updates"]').waitFor({ timeout: 5000 });
}

function keychainNames() {
  const out = execFileSync('cmdkey', ['/list'], { encoding: 'utf8' });
  return out
    .split(/\r?\n/)
    .filter((l) => /target:/i.test(l) && /kalem-ai/i.test(l))
    .map((l) => l.trim())
    .sort();
}

async function main() {
  mkdirSync(OUT, { recursive: true });
  if (!DIR) throw new Error('--dir is required');
  console.log(`kalem update smoke (${FLAVOUR}): ${DIR}`);
  const userExeBefore = sha(USER_EXE);
  rmSync(LOG, { force: true });
  serve(null);
  server = spawn(process.execPath, [join(process.cwd(), 'update-server.mjs'), SERVE, LOG, '47613'], { stdio: 'ignore' });
  let project;
  const keysBefore = FLAVOUR === 'ai' ? keychainNames() : [];
  try {
    await step(`install ${V1} silently (Kalem Update Test, per user)`, async () => {
      kill();
      const r = spawnSync(setup(V1), ['/S'], { stdio: 'ignore' });
      if (r.status !== 0) throw new Error(`setup exit ${r.status}`);
      await poll(async () => existsSync(EXE), { what: EXE });
      return EXE;
    });
    await step('launch over CDP (the overlay\'s port, on every launch)', async () => {
      await launch();
      const s = await status();
      if (s.version !== V1 || s.state === 'disabled') throw new Error(JSON.stringify(s));
      return `${s.version}, ${s.channel}, ${s.flavour}`;
    });
    await step('the alpha note: untick automatic checks, Got it (smoke-alpha-note.png)', async () => {
      const note = page.locator('[data-testid="alpha-note"]');
      await note.waitFor({ timeout: 5000 });
      await page.screenshot({ path: join(OUT, 'smoke-alpha-note.png') });
      const box = page.locator('[data-testid="alpha-note-auto"]');
      if (await box.isChecked()) await box.click();
      await page.locator('[data-testid="alpha-note-ok"]').click();
      await poll(async () => (await note.count()) === 0, { what: 'the note gone' });
      const s = await status();
      if (s.settings.auto || !s.settings.note_seen) throw new Error(JSON.stringify(s.settings));
    });
    await step('off sends nothing: 90 s, then a restart and 90 s more: 0 requests', async () => {
      await sleep(90_000);
      if (requests().length) throw new Error(`${requests().length} requests`);
      await restartApp();
      await sleep(90_000);
      if (requests().length) throw new Error(`${requests().length} requests after a restart`);
      return '0 requests in 180 s';
    });
    await step(`positive control: auto on, restart: 0 at ${BEFORE_FIRST_CHECK_MS / 1000} s, exactly one manifest GET by ${(FIRST_CHECK_MS + 10_000) / 1000} s (User-Agent kalem-update, no query)`, async () => {
      await openSettings();
      await page.locator('[data-testid="update-auto"]').check();
      await restartApp();
      const preWait = BEFORE_FIRST_CHECK_MS - (Date.now() - launchedAt);
      if (preWait > 0) await sleep(preWait);
      const elapsedMs = Date.now() - launchedAt;
      if (requests().length) throw new Error(`${requests().length} requests after ${elapsedMs} ms (before ${BEFORE_FIRST_CHECK_MS / 1000} s)`);
      await poll(async () => requests().length >= 1, { timeout: Math.max(5_000, FIRST_CHECK_MS + 10_000 - elapsedMs), what: 'the automatic check' });
      await sleep(2000);
      const r = requests();
      if (r.length !== 1 || r[0].path !== `/${manifest}` || r[0].query !== '') throw new Error(JSON.stringify(r));
      if (r[0].headers['user-agent'] !== 'kalem-update') throw new Error(`User-Agent ${r[0].headers['user-agent']}`);
      const extra = Object.keys(r[0].headers).filter((h) => !['host', 'user-agent', 'accept', 'accept-encoding', 'connection'].includes(h));
      if (extra.length) throw new Error(`other headers: ${extra.join(', ')}`);
      return `${r[0].method} ${r[0].path}, User-Agent ${r[0].headers['user-agent']}`;
    });
    for (const [variant, failure, noSetupGet] of [['tampered', 'bad_signature', false], ['cross', 'wrong_flavour', true]]) {
      await step(`refused: ${variant} → ${failure}${noSetupGet ? ' with no setup GET' : ''}; the install and %TEMP% as they were`, async () => {
        const exeBefore = sha(EXE);
        const tempBefore = tempListing();
        const before = requests().length;
        serve(variant);
        await openSettings();
        await page.locator('[data-testid="update-check"]').click();
        await poll(async () => (await page.locator('[data-testid="update-status"]').getAttribute('data-failure')) === failure, { timeout: 60_000, what: failure });
        const got = requests().slice(before);
        if (noSetupGet && got.some((r) => r.path.endsWith('.exe'))) throw new Error('the setup was requested');
        if (sha(EXE) !== exeBefore) throw new Error('the installed exe changed');
        const newTemp = [...tempListing()].filter((n) => !tempBefore.has(n) && /kalem/i.test(n));
        if (newTemp.length) throw new Error(`new in %TEMP%: ${newTemp.join(', ')}`);
        if (await page.locator('[data-testid="toast"][data-kind="error"]').count()) throw new Error('an error toast');
        await page.keyboard.press('Escape');
        return `${got.map((r) => r.path).join(', ')}`;
      });
    }
    await step(`the good update: type a line, Check now, Restart to update → ${V2} (smoke-updated.png)`, async () => {
      project = join(tmpdir(), `kalem-update-smoke-${Date.now()}`);
      await invoke('project_create', { path: project, title: 'Update smoke' });
      await invoke('project_close', {});
      await page.reload({ waitUntil: 'load' });
      await page.locator('[data-testid="recent-item"]').filter({ hasText: 'Update smoke' }).first().click();
      await page.locator('[data-testid="new-scene"]').click();
      await page.locator('[data-testid="editor-host"] .cm-content').first().waitFor({ timeout: 10_000 });
      await page.keyboard.press('Escape');
      await page.locator('[data-testid="editor-host"] .cm-content').first().click();
      const LINE = 'The ferry came back after the update.';
      await page.keyboard.type(LINE, { delay: 10 });
      let mcp;
      if (FLAVOUR === 'ai') {
        mcp = spawn(MCP, [project], { stdio: ['pipe', 'ignore', 'ignore'], detached: true, windowsHide: true });
        mcp.on('error', () => {});
        mcp.stdin.on('error', () => {});
      }
      serve('good');
      await openSettings();
      await page.locator('[data-testid="update-check"]').click();
      await page.locator('[data-testid="update-restart"]').waitFor({ timeout: 90_000 });
      await page.keyboard.press('Escape');
      await page.locator('[data-testid="editor-host"] .cm-content').first().click();
      await page.keyboard.press('Control+End');
      const LINE2 = ' Restart saved this.';
      await page.keyboard.type(LINE2);
      await openSettings();
      const onDiskNow = (needle) =>
        readdirSync(join(project, 'manuscript'), { recursive: true })
          .filter((f) => String(f).endsWith('.md'))
          .some((f) => readFileSync(join(project, 'manuscript', String(f)), 'utf8').includes(needle));
      const flushProved = !onDiskNow(LINE2.trim());
      const v2exe = join(DIR, FLAVOUR, 'v2-kalem.exe');
      await page.locator('[data-testid="update-restart"]').click();
      await browser.close().catch(() => {});
      let relaunched = true;
      await poll(async () => sha(EXE) === sha(v2exe), { timeout: 120_000, every: 1000, what: 'the .2 exe installed' });
      try {
        await attach();
      } catch {
        relaunched = false;
        await launch();
      }
      const s = await status();
      if (s.version !== V2) throw new Error(`running ${s.version}`);
      await page.locator('[data-testid="toast"]').filter({ hasText: V2 }).first().waitFor({ timeout: 10_000 });
      await page.locator('[data-testid="binder-tree"]').waitFor({ timeout: 10_000 });
      await page.screenshot({ path: join(OUT, 'smoke-updated.png') });
      if (!onDiskNow(LINE)) throw new Error('the typed line is not on disk');
      if (!onDiskNow(LINE2.trim())) throw new Error('the line typed just before Restart is not on disk (Restart did not flush)');
      const flushNote = flushProved ? 'Restart flushed the last line' : 'the last line was autosaved before the click (flush not proved this run)';
      let mcpNote = '';
      if (FLAVOUR === 'ai') {
        mcp?.kill();
        if (sha(MCP) !== sha(join(DIR, FLAVOUR, 'v2-kalem-mcp.exe'))) throw new Error('kalem-mcp.exe was not replaced');
        const fresh = spawn(MCP, [project], { stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true });
        try {
          const answer = await new Promise((resolve, reject) => {
            let buf = '';
            const t = setTimeout(() => reject(new Error('kalem-mcp did not answer initialize in 15 s')), 15_000);
            fresh.on('error', reject);
            fresh.stdout.on('data', (d) => {
              buf += d;
              const nl = buf.indexOf('\n');
              if (nl >= 0) {
                clearTimeout(t);
                resolve(JSON.parse(buf.slice(0, nl)));
              }
            });
            fresh.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'update-smoke', version: '0' } } })}\n`);
          });
          if (answer.result?.serverInfo?.name !== 'kalem') throw new Error(`kalem-mcp initialize: ${JSON.stringify(answer).slice(0, 200)}`);
        } finally {
          fresh.kill();
        }
        await openSettings();
        const editionEl = page.locator('[data-testid="about-edition"]');
        await editionEl.filter({ hasText: 'With AI' }).waitFor({ timeout: 10_000 }).catch(() => {});
        const edition = (await editionEl.textContent())?.trim() ?? '';
        if (!edition.includes('With AI')) throw new Error(`About says "${edition}"`);
        mcpNote = `; kalem-mcp replaced and answers initialize; About: ${edition}`;
      }
      return `${relaunched ? 'the installer relaunched Kalem' : 'started by hand (no /R relaunch)'}; the lines on disk (${flushNote}); project reopened${mcpNote}`;
    });
    if (FLAVOUR === 'ai') {
      await step("the user's kalem-ai keychain entries unchanged; the test app wrote only under kalem-ai-updatetest", async () => {
        const after = keychainNames();
        const user = (list) => list.filter((n) => !/kalem-ai-updatetest/i.test(n));
        if (JSON.stringify(user(after)) !== JSON.stringify(user(keysBefore))) throw new Error(`the user's entries changed: ${user(keysBefore).length} before, ${user(after).length} after`);
        return `${user(after).length} user entr${user(after).length === 1 ? 'y' : 'ies'} unchanged; ${after.length - user(after).length} test entr${after.length - user(after).length === 1 ? 'y' : 'ies'}`;
      });
    }
  } finally {
    await browser?.close().catch(() => {});
    kill();
    server?.kill();
    const un = join(INSTALL, 'uninstall.exe');
    if (existsSync(un)) spawnSync(un, ['/S'], { stdio: 'ignore' });
    for (const d of [join(process.env.APPDATA, 'ink.kalem.updatetest'), join(LOCAL, 'ink.kalem.updatetest')]) rmSync(d, { recursive: true, force: true });
    if (project) rmSync(project, { recursive: true, force: true });
    if (sha(USER_EXE) !== userExeBefore) steps.push({ name: 'the user\'s own Kalem unchanged', ok: false, error: 'kalem.exe of ink.kalem changed' });
    writeFileSync(join(OUT, `update-${FLAVOUR}-report.json`), JSON.stringify({ flavour: FLAVOUR, steps }, null, 2));
  }
}

main().then(
  () => {
    const bad = steps.filter((s) => !s.ok).length;
    console.log(`UPDATE STEPS: ${bad ? 'FAIL' : 'PASS'}  (${steps.length - bad}/${steps.length})`);
    process.exit(bad ? 1 : 0);
  },
  (e) => {
    console.log(`UPDATE STEPS: FAIL  (${e?.message ?? e})`);
    process.exit(1);
  },
);
