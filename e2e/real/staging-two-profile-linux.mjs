import { execFile, spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { open, mkdir, mkdtemp, rm } from 'node:fs/promises';
import { createServer } from 'node:net';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { promisify } from 'node:util';
import { runStagingChecklist } from './staging-checklist.mjs';
import { cleanupLinuxProfiles } from './staging-profile-cleanup.mjs';
import { webdriver, WebDriverPage } from './staging-webdriver.mjs';

const [workspace, runFile, driver] = process.argv.slice(2);
const id = workspace?.match(/^\/tmp\/kalem-staging-linux\.([A-Za-z0-9]{8})$/)?.[1];
if (!id || !process.env.DBUS_SESSION_BUS_ADDRESS?.startsWith(`unix:path=${workspace}/bus,`) || !runFile || !driver) {
  throw new Error('Run e2e/real/run-staging-two-profile-linux.sh to start a private D-Bus session');
}
delete process.env.G_MESSAGES_DEBUG;
delete process.env.RUST_LOG;
const runCommand = promisify(execFile);
const root = '/tmp/kalem-scratch/7a';
await mkdir(root, { recursive: true });
const output = await mkdtemp(join(root, 'linux.'));
console.log(`Screenshots and report: ${output} (run id ${id})`);
const keyring = join(workspace, 'keyring');
let secretService;

async function launchProcess(binary, args, env, log, input) {
  const destination = await open(join(output, log), 'a', 0o600);
  try {
    const process = spawn(binary, args, {
      env, cwd: workspace, detached: true, stdio: [input === undefined ? 'ignore' : 'pipe', 'ignore', destination.fd],
    });
    if (input !== undefined) {
      process.stdin.on('error', () => {});
      process.stdin.end(input);
    }
    await new Promise((resolve, reject) => {
      process.once('spawn', resolve);
      process.on('error', reject);
    });
    return process;
  } finally {
    await destination.close();
  }
}

async function tryStopGroup(child) {
  if (!child?.pid) return;
  function signal(name) {
    try {
      process.kill(-child.pid, name);
      return true;
    } catch (error) {
      if (error.code !== 'ESRCH') throw error;
      return false;
    }
  }
  if (signal('SIGTERM')) {
    const deadline = performance.now() + 1_500;
    while (signal(0) && performance.now() < deadline) await delay(50);
    signal('SIGKILL');
  }
}

async function startKeyring(waitFor) {
  const data = join(keyring, 'data');
  const runtime = join(keyring, 'runtime');
  const control = join(runtime, 'keyring');
  await mkdir(data, { recursive: true, mode: 0o700 });
  await mkdir(runtime, { mode: 0o700 });
  const env = { ...process.env, XDG_DATA_HOME: data, XDG_RUNTIME_DIR: runtime };
  delete env.GNOME_KEYRING_CONTROL;
  delete env.GNOME_KEYRING_PID;
  secretService = await launchProcess('gnome-keyring-daemon',
    ['--foreground', '--components=secrets', '--unlock', '--control-directory', control],
    env, 'keyring.log', randomBytes(32).toString('hex'));
  const bus = ['call', '--session', '--dest', 'org.freedesktop.secrets'];
  await waitFor(async () => {
    if (secretService.exitCode !== null || secretService.signalCode !== null) throw new Error('Private keyring exited');
    try {
      const { stdout: owner } = await runCommand('gdbus', [
        'call', '--session', '--dest', 'org.freedesktop.DBus', '--object-path', '/org/freedesktop/DBus',
        '--method', 'org.freedesktop.DBus.GetConnectionUnixProcessID', 'org.freedesktop.secrets',
      ], { timeout: 1_000 });
      if (Number(owner.match(/uint32 (\d+)/)?.[1]) !== secretService.pid) return false;
      const { stdout: alias } = await runCommand('gdbus',
        [...bus, '--object-path', '/org/freedesktop/secrets', '--method', 'org.freedesktop.Secret.Service.ReadAlias', 'default'],
        { timeout: 1_000 });
      const collection = alias.match(/'(\/org\/freedesktop\/secrets\/collection\/[^']+)'/)?.[1];
      if (!collection) return false;
      const { stdout: unlocked } = await runCommand('gdbus',
        [...bus, '--object-path', collection, '--method', 'org.freedesktop.DBus.Properties.Get', 'org.freedesktop.Secret.Collection', 'Locked'],
        { timeout: 1_000 });
      return unlocked.trim() === '(<false>,)';
    } catch {
      return false;
    }
  }, 'private unlocked Secret Service', 8_000);
}

async function freePorts() {
  const listeners = [createServer(), createServer()];
  try {
    for (const listener of listeners) {
      await new Promise((resolve, reject) => {
        listener.once('error', reject);
        listener.listen(0, '127.0.0.1', resolve);
      });
    }
    return listeners.map((listener) => listener.address().port);
  } finally {
    await Promise.all(listeners.map((listener) => new Promise((resolve) => listener.close(resolve))));
  }
}

async function start(app, { waitFor, phase, CheckFailed }) {
  if (app.side === 'a') await startKeyring(waitFor);
  const [port, native] = await freePorts();
  const endpoint = `http://127.0.0.1:${port}`;
  app.process = await launchProcess(driver, ['--port', String(port), '--native-port', String(native)], {
    ...process.env,
    KALEM_PROFILE: `staging-e2e-${id}-${app.side}`,
    KALEM_STAGING_E2E_CHALLENGE: '1',
  }, `kalem-${app.side}.log`);
  await waitFor(async () => {
    if (app.process.exitCode !== null || app.process.signalCode !== null) throw new CheckFailed('tauri-driver exited before WebDriver was ready');
    return (await webdriver(endpoint, 'GET', '/status', undefined, 500).catch(() => null))?.ready;
  }, phase, 8_000);
  const { sessionId } = await webdriver(endpoint, 'POST', '/session', {
    capabilities: { alwaysMatch: { 'tauri:options': { application: runFile }, timeouts: { script: 15_000 } } },
  });
  app.page = new WebDriverPage(endpoint, sessionId, app.side.toUpperCase());
}

async function stop(app) {
  try {
    await app.page?.close();
  } finally {
    await tryStopGroup(app.process);
  }
}

async function cleanup() {
  try {
    await tryStopGroup(secretService);
  } finally {
    await cleanupLinuxProfiles(id, keyring);
  }
  return 'Removed local artifacts for both test profiles';
}

const interrupted = new AbortController();
for (const signal of ['SIGINT', 'SIGTERM']) {
  process.on(signal, () => interrupted.abort());
}

try {
  await runStagingChecklist({
    id, workspace, output, start, stop, cleanup, stopOnSignupRefusal: true, diagnosePeer: true, signal: interrupted.signal,
    screenshot: (page, path, masks) => page.screenshot(path, masks),
  });
} finally {
  await rm(workspace, { recursive: true, force: true });
}
