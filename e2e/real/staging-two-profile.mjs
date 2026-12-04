import { spawn, spawnSync } from 'node:child_process';
import { createServer } from 'node:net';
import { setTimeout as delay } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';
import { cleanupStagingProfiles } from './staging-profile-cleanup.mjs';
import { runStagingChecklist } from './staging-checklist.mjs';

delete process.env.DEBUG;
delete process.env.PWDEBUG;
const { chromium } = await import(pathToFileURL(process.argv[2]).href);
const output = process.argv[3];
const workspace = process.cwd();
const id = process.argv[4];

async function freePort() {
  const listener = createServer();
  await new Promise((resolve, reject) => {
    listener.once('error', reject);
    listener.listen(0, '127.0.0.1', resolve);
  });
  const { port } = listener.address();
  await new Promise((resolve) => listener.close(resolve));
  return port;
}

async function start(app, { phase, waitFor, UI, CheckFailed }) {
  const port = await freePort();
  const endpoint = `http://127.0.0.1:${port}`;
  app.process = spawn('cmd.exe', ['/d', '/c', `run-staging-${app.side}.cmd`, String(port), `staging-e2e-${id}-${app.side}`], {
    stdio: 'ignore',
    env: { ...process.env, KALEM_STAGING_E2E_CHALLENGE: '1' },
  });
  app.process.on('error', () => {});
  await waitFor(async () => {
    if (!app.process.pid || app.process.exitCode !== null) throw new CheckFailed('Windows launcher exited before CDP was ready');
    const reply = await fetch(`${endpoint}/json/version`, { signal: AbortSignal.timeout(500) }).catch(() => null);
    return reply?.ok;
  }, phase, 15_000);
  app.browser = await chromium.connectOverCDP(endpoint, { timeout: UI });
  await waitFor(() => {
    app.page = app.browser.contexts().flatMap((context) => context.pages()).find((page) => {
      const url = new URL(page.url());
      return url.hostname === 'tauri.localhost' || (url.protocol === 'tauri:' && url.hostname === 'localhost');
    });
    return app.page;
  }, 'Kalem WebView', UI);
  app.page.setDefaultTimeout(UI);
}

async function stop(app) {
  if (app.page && !app.page.isClosed()) {
    await app.page.getByTestId('window-close').click({ timeout: 1_500 }).catch(() => {});
  }
  if (app.browser) await app.browser.close().catch(() => {});
  if (app.process?.pid && app.process.exitCode === null) {
    const exited = await Promise.race([
      new Promise((resolve) => app.process.once('exit', () => resolve(true))),
      delay(3_000, false),
    ]);
    if (!exited) {
      const killed = spawnSync('taskkill.exe', ['/pid', String(app.process.pid), '/t', '/f'], { stdio: 'ignore', timeout: 5_000 });
      if (killed.status !== 0 && app.process.exitCode === null) throw new CheckFailed('Windows launcher did not close');
    }
  }
}

async function screenshot(page, path, masks) {
  await page.screenshot({ path, mask: masks.map((name) => page.getByTestId(name)), timeout: 4_000 });
}

await runStagingChecklist({
  id, workspace, output, start, stop, screenshot, cleanup: () => cleanupStagingProfiles(id),
});
