import { randomBytes } from 'node:crypto';
import { copyFile, cp, mkdir, readFile, stat, unlink, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

export async function runStagingChecklist({
  id, workspace, output, start, stop, screenshot, cleanup, stopOnSignupRefusal = false, diagnosePeer = false, signal,
}) {
  if (!/^[A-Za-z0-9]{8}$/.test(id)) throw new Error('Missing or invalid staging run id');
  const login = `e4-smoke-${randomBytes(12).toString('hex')}`;
  const password = randomBytes(24).toString('base64url');
  const kitPath = join(workspace, 'recovery-kit.txt');
  const fixtures = ['Join scene', 'Clash scene', 'Trash scene', 'History scene'];
  const title1 = 'Staging smoke book one';
  const title2 = 'Staging smoke book two';
  const aRoot = join(workspace, 'a', title1);
  const bRoot = join(workspace, 'b', title1);
  const aSecond = join(workspace, 'a', title2);
  const bSecond = join(workspace, 'b', title2);
  const a = { side: 'a' };
  const b = { side: 'b' };
  const UI = 8_000;
  const SYNC = 35_000;
  const HISTORY = 240_000;
  const archive1 = 'Archived line for online History.';
  const live1 = ' A newer live line after the archive.';
  const archive2 = 'Archived line for book two.';
  const live2 = ' A newer live line in book two.';
  const lateEdit = ' B wrote after the fresh download.';
  const rows = [];
  let phase = '';
  let signupSubmitted = false;
  let signupRefused = false;
  let accountDeleted = false;

  class CheckFailed extends Error {}

  async function waitFor(check, description, timeout = SYNC) {
    const deadline = performance.now() + timeout;
    do {
      if (await check()) return;
      await delay(200);
    } while (performance.now() < deadline);
    throw new CheckFailed(`${description} timed out after ${timeout / 1000} s`);
  }

  async function assert(condition, description) {
    if (!(await condition)) throw new CheckFailed(description);
  }

  async function press(locator, label, timeout = UI) {
    if (label !== undefined) await locator.and(locator.page().getByRole('button', { name: label, exact: true })).click({ timeout });
    else await locator.click({ timeout });
  }

  async function ipc(page, command, args = {}, allowSignedOut = false) {
    return page.evaluate(async ({ command, args, allowSignedOut }) => {
      let timer;
      try {
        return await Promise.race([
          window.__TAURI_INTERNALS__.invoke(command, args),
          new Promise((_, reject) => { timer = setTimeout(() => reject(new Error('IPC timeout')), 12_000); }),
        ]);
      } catch (error) {
        if (allowSignedOut && error?.message === 'sign in to Sync first') return { kind: 'signed_out' };
        throw error;
      } finally {
        clearTimeout(timer);
      }
    }, { command, args, allowSignedOut });
  }

  async function openSync(page) {
    if (!(await page.getByTestId('settings-sheet').isVisible())) await press(page.getByTestId('settings-open'));
    await press(page.getByTestId('settings-tab-sync'));
  }

  async function closeSettings(page) {
    const close = page.getByTestId('settings-close');
    if (await close.isVisible()) await press(close);
  }

  async function verifyStaging(page) {
    await page.getByTestId('titlebar-preview').filter({ hasText: /^Staging$/ }).waitFor();
    await press(page.getByTestId('settings-open'));
    await press(page.getByTestId('settings-tab-general'));
    await page.getByTestId('settings-language').locator('input[value=en]').check();
    await openSync(page);
    await page.getByTestId('sync-preview-account').waitFor();
    await assert(page.getByTestId('sync-preview-off').count().then((count) => count === 0), 'Staging needs its header file. Stopping before sign-up.');
    await page.getByRole('button', { name: 'Sign up', exact: true }).waitFor();
  }

  async function pickPath(page, command, path, button) {
    await page.evaluate(({ command, path }) => {
      const fetch = window.fetch;
      const url = window.__TAURI_INTERNALS__.convertFileSrc(`plugin:dialog|${command}`, 'ipc');
      window.__stagingPicker = () => { window.fetch = fetch; };
      window.fetch = (resource, options) => {
        if (resource !== url) return fetch(resource, options);
        window.__stagingPicker();
        delete window.__stagingPicker;
        return Promise.resolve(new Response(JSON.stringify(path), {
          headers: { 'content-type': 'application/json', 'tauri-response': 'ok' },
        }));
      };
    }, { command, path });
    try {
      await button.click();
      await page.waitForFunction(() => !window.__stagingPicker, undefined, { timeout: UI });
    } finally {
      await page.evaluate(() => {
        window.__stagingPicker?.();
        delete window.__stagingPicker;
      });
    }
  }

  async function watchSignup(page) {
    await page.evaluate((stopOnRefusal) => {
      const fetch = window.fetch;
      const ipc = (cmd) => window.__TAURI_INTERNALS__.convertFileSrc(cmd, 'ipc');
      const start = ipc('sync_signup_start');
      const finish = ipc('sync_signup_finish');
      const progress = { finishSent: false, challengeError: null, refused: false, stop: () => { window.fetch = fetch; } };
      window.__stagingSignup = progress;
      window.fetch = async (resource, options) => {
        if (resource === finish) progress.finishSent = true;
        const response = await fetch(resource, options);
        if (resource === start && response.headers.get('tauri-response') !== 'ok') {
          const error = await response.clone().json().catch(() => null);
          const expected = 'Sync did not answer as hoped: ';
          const safeReasons = [
            'the server is busy; retry later',
            'the governor refused the call',
            'the network failed',
            'the request timed out',
          ];
          const reason = safeReasons.find((reason) => error?.message === expected + reason);
          progress.challengeError = reason ?? 'the app rejected the challenge request';
        }
        if (resource === finish && stopOnRefusal) {
          const reply = await response.clone().json().catch(() => null);
          progress.refused = reply?.kind === 'closing' ||
            reply?.message === 'Sync did not answer as hoped: the server is busy; retry later';
        }
        return response;
      };
    }, stopOnSignupRefusal);
  }

  async function signUp(page) {
    phase = 'load the sign-up notices';
    await press(page.getByTestId('sync-signup-open'), 'Sign up');
    await page.getByRole('heading', { name: 'Before you start', exact: true }).waitFor();
    const next = page.getByTestId('sync-signup-continue');
    await press(next, 'Continue', 12_000);
    phase = 'select the sign-up login kind';
    await page.getByRole('radio', { name: 'A username', exact: true }).check();
    phase = 'enter the generated username';
    await page.getByTestId('sync-signup-username').fill(login);
    await press(next, 'Continue');
    phase = 'enter and score the generated password';
    await press(page.getByTestId('sync-signup-pass-write-own'), 'Write your own instead');
    await page.getByTestId('sync-signup-pass-field').fill(password);
    await page.getByTestId('sync-signup-pass-meter').filter({ hasText: /^Strong enough$/ }).waitFor();
    await press(next, 'Continue');
    phase = 'solve the staging challenge and create the trial';
    await watchSignup(page);
    signupSubmitted = true;
    await press(next, 'Continue in your browser');
    const kit = page.getByTestId('sync-kit-paper');
    const alert = page.getByTestId('sync-signup-line');
    await kit.or(alert).first().waitFor({ timeout: SYNC });
    if (!(await kit.isVisible())) {
      const allowed = [
        "Kalem couldn't open that page in your browser.",
        'The check in your browser ran out. Start it again.',
        'Sign-ups are closed for now.',
        "Couldn't reach Kalem Sync. Check your connection and try again.",
        'Kalem Sync is busy right now. Try again in a moment.',
      ];
      const { challengeError: reason, refused } = await page.evaluate(() => {
        const { challengeError, refused } = window.__stagingSignup;
        return { challengeError, refused };
      });
      const line = await alert.textContent();
      if (refused) {
        signupRefused = true;
        throw new CheckFailed('Staging refused trial creation (sign-ups closed or server busy, including the daily cap).');
      }
      throw new CheckFailed(reason ? `Staging challenge creation failed: ${reason}`
        : allowed.includes(line) ? line : 'Sign-up returned an error before showing the kit.');
    }
    await page.evaluate(() => window.__stagingSignup.stop());
    phase = 'save and confirm the recovery kit';
    await pickPath(page, 'save', kitPath, kit.getByRole('button', { name: 'Save…', exact: true }));
    await waitFor(async () => (await stat(kitPath).catch(() => null))?.size > 0, 'recovery kit file', UI);
    const gate = page.getByTestId('sync-kit-gate');
    const groupLabel = await gate.locator('label[for]').innerText();
    const groupIndex = Number(groupLabel.match(/\b([1-7])\b/)?.[1]) - 1;
    const keyLine = (await readFile(kitPath, 'utf8')).split(/\r?\n/).find((line) =>
      /^Recovery key: [A-Z0-9]{4}(?:-[A-Z0-9]{4}){6}$/.test(line),
    );
    if (!keyLine || groupIndex < 0 || !Number.isInteger(groupIndex)) {
      throw new CheckFailed('The saved recovery kit or requested group could not be read.');
    }
    const field = gate.getByTestId('sync-kit-typeback');
    await field.fill(keyLine.slice('Recovery key: '.length).split('-')[groupIndex]);
    await field.press('Enter');
    await kit.waitFor({ state: 'hidden' });
    await page.getByText(/^Recovery kit saved on /).waitFor();
    await page.getByTestId('sync-account').getByText('Trial', { exact: true }).waitFor();
    await waitFor(async () => (await page.getByTestId('sync-device-row').count()) === 1, 'one signed-in device');
  }

  async function signIn(page) {
    await openSync(page);
    await press(page.getByTestId('sync-signin-open'), 'Sign in');
    await page.getByTestId('sync-signin-login').fill(login);
    await page.getByTestId('sync-signin-password').fill(password);
    await press(page.getByTestId('sync-signin-submit'), 'Sign in');
    await page.getByTestId('sync-account').getByText('Trial', { exact: true }).waitFor({ timeout: SYNC });
  }

  async function deleteAccount(page) {
    try {
      await openSync(page);
      const button = page.getByTestId('sync-delete-open');
      if (await button.isVisible()) {
        await press(button, 'Delete account…');
        const sheet = page.getByTestId('sync-delete-sheet');
        await sheet.getByTestId('sync-password-field').fill(password);
        await press(sheet.getByTestId('sync-password-action'), 'Delete account');
        await page.getByText('Account deleted. The books on this device are untouched.', { exact: true }).waitFor({ timeout: SYNC });
        await page.getByRole('button', { name: 'Sign up', exact: true }).waitFor();
        return 'account deletion confirmed';
      }
    } catch {
    }

    if (await page.getByTestId('sync-keys-retry').isVisible()) {
      await ipc(page, 'sync_keys_retry', { choice: 'retry' });
    }
    const remove = () => ipc(page, 'sync_account_delete', { password }, true);
    let reply = await remove();
    if (reply.kind === 'signed_out') {
      const signin = await ipc(page, 'sync_signin', { login, password });
      if (signin.kind === 'bad_credentials') return 'generated credentials have no account on staging';
      await assert(signin.kind === 'signed_in', 'could not reattach to the trial for deletion');
      reply = await remove();
    }
    await assert(reply.kind === 'deleted', 'account deletion could not be confirmed');
    return 'account deleted via cleanup IPC';
  }

  const bookHeading = (page, title) => page.getByTestId('crumb').locator('strong').filter({ hasText: title });
  const scene = (page, title) => page.getByTestId('binder-node').filter({ has: page.getByText(title, { exact: true }) });
  const trashRow = (page) => page.getByTestId('binder-trash-node').filter({ hasText: 'Trash scene' });
  const editor = (page) => page.getByTestId('editor-host').locator('.cm-content');

  async function closeBook(page) {
    await closeSettings(page);
    await press(page.getByTestId('project-menu-open'));
    await press(page.getByTestId('project-close'));
    await page.getByTestId('welcome').waitFor();
  }

  async function openBook(page, root, title) {
    await pickPath(page, 'open', root, page.getByTestId('welcome-open'));
    await bookHeading(page, title).waitFor();
  }

  async function makeBook(page, root, title, titles) {
    const parent = dirname(root);
    await mkdir(parent, { recursive: true });
    await page.getByTestId('welcome-title').fill(title);
    await pickPath(page, 'open', parent, page.getByTestId('welcome-create'));
    await bookHeading(page, title).waitFor();
    const tree = await ipc(page, 'binder_tree');
    const files = {};
    for (const name of titles) {
      const node = await ipc(page, 'node_create', { parent: tree.manuscript.id, kind: 'doc', title: name });
      const old = await ipc(page, 'doc_read', { id: node.id });
      const reply = await ipc(page, 'doc_write', { id: node.id, body: `Synthetic baseline for ${name}.\n`, baseHash: old.hash });
      await assert(reply.kind === 'written', 'seed scene did not save');
      files[name] = node.tree.manuscript.children.find((child) => child.id === node.id).path;
    }
    await closeBook(page);
    await openBook(page, root, title);
    return files;
  }

  async function settled(page) {
    await page.getByTestId('sync-state').filter({ hasText: /^Synced · / }).waitFor({ timeout: SYNC });
  }

  async function syncBook(page) {
    await openSync(page);
    await press(page.getByTestId('sync-book-on'), 'Turn on');
    await page.getByRole('heading', { name: 'Before the first sync', exact: true }).waitFor();
    await press(page.getByRole('button', { name: 'Start', exact: true }));
    await closeSettings(page);
    await settled(page);
  }

  function findNode(nodes, title) {
    for (const node of nodes ?? []) {
      if (node.title === title) return node;
      const inner = findNode(node.children, title);
      if (inner) return inner;
    }
    return null;
  }

  async function sceneShown(page, title) {
    await page.getByTestId('scene-title').filter({ hasText: title }).waitFor();
    const node = findNode((await ipc(page, 'binder_tree')).manuscript.children, title);
    await assert(node !== null, `no scene titled ${title}`);
    const first = (await ipc(page, 'doc_read', { id: node.id })).body.split('\n').find((line) => line.trim() !== '');
    if (first !== undefined) await editor(page).filter({ hasText: first.trim() }).waitFor();
  }

  async function toWrite(page) {
    await page.getByTestId('spine-write').click();
    await page.getByTestId('spine-write').and(page.locator('[aria-current="page"]')).waitFor();
  }

  async function edit(page, title, text) {
    await closeSettings(page);
    await toWrite(page);
    await press(page.getByTestId('contents-jump-manuscript'));
    await scene(page, title).click();
    await sceneShown(page, title);
    await editor(page).press('Control+End');
    await page.keyboard.insertText(text);
    await editor(page).filter({ hasText: text }).waitFor();
    await page.getByTestId('save-state').filter({ hasText: /^Saved$/ }).waitFor();
  }

  async function readScene(page, title, text) {
    await closeSettings(page);
    await toWrite(page);
    await press(page.getByTestId('contents-jump-manuscript'));
    await scene(page, title).click({ timeout: SYNC });
    await editor(page).filter({ hasText: text }).waitFor({ timeout: SYNC });
    await settled(page);
  }

  async function sceneNode(page, title) {
    const node = findNode((await ipc(page, 'binder_tree')).manuscript.children, title);
    await assert(node !== null, `no scene titled ${title}`);
    return node;
  }

  async function body(page, title) {
    return (await ipc(page, 'doc_read', { id: (await sceneNode(page, title)).id })).body;
  }

  async function bookStatus(page) {
    return (await ipc(page, 'sync_status', {}, true))?.book ?? null;
  }

  async function storageShows(page, pattern) {
    const line = page.getByTestId('sync-storage').locator('p').filter({ hasText: pattern }).first();
    for (let attempt = 0; attempt < 4; attempt++) {
      await closeSettings(page);
      await openSync(page);
      if (await line.waitFor({ timeout: 10_000 }).then(() => true, () => false)) return line.textContent();
    }
    throw new CheckFailed(`Storage never showed ${pattern}`);
  }

  async function historyOn(page) {
    await openSync(page);
    const toggle = page.getByTestId('sync-history-toggle');
    await toggle.and(page.locator('[aria-checked="false"][aria-disabled="false"]')).waitFor({ timeout: SYNC });
    await press(toggle);
    const sheet = page.getByTestId('sync-history-on-sheet');
    await sheet.waitFor();
    await press(sheet.getByTestId('sync-book-confirm'), 'Turn on online History');
    await sheet.waitFor({ state: 'hidden', timeout: SYNC });
    await toggle.and(page.locator('[aria-checked="true"]')).waitFor({ timeout: SYNC });
  }

  async function saveVersionOnline(page, title, label, sceneTitle) {
    const status = async () => {
      const book = await bookStatus(page);
      return {
        stage: book?.stage ?? null,
        pending: book?.history_publication?.pending_uploads ?? null,
        enabled: book?.history_publication?.enabled ?? null,
        parked: Boolean(book?.history_publication?.parked_oid),
        gap: book?.history_publication?.gap ?? null,
        reserve: book?.history_publication?.reserve ?? null,
        bytes: book?.history_inventory?.bytes ?? null,
        confirmed: book?.history_inventory?.confirmed ?? null,
        wait: book?.history_wait ?? null,
        localPending: book?.local_pending ?? null,
      };
    };
    const t0 = performance.now();
    const samples = [];
    const sample = async () => {
      const now = await status();
      const last = samples.at(-1);
      const { s: _, ...prev } = last ?? {};
      if (!last || JSON.stringify(prev) !== JSON.stringify(now)) samples.push({ s: ((performance.now() - t0) / 1000).toFixed(1), ...now });
      return now;
    };
    const before = (await sample()).bytes ?? 0;
    const version = await ipc(page, 'history_snapshot', { title });
    const done = (now) => now.enabled && now.pending === 0 && now.confirmed && (now.bytes ?? 0) > before;
    const keep = (extra) => writeFile(join(output, `history-${label}.json`), JSON.stringify({ before, samples, ...extra }, null, 1));
    try {
      await waitFor(async () => done(await sample()), 'the version saved online', HISTORY);
    } catch (error) {
      const versions = (await ipc(page, 'history_list', { id: null }).catch(() => [])).map((v) => ({ kind: v.kind, reason: v.reason, title: v.title === title ? '<this snapshot>' : v.title ? '<other title>' : null, at: v.at }));
      await ipc(page, 'sync_focus').catch(() => {});
      let nudged = await waitFor(async () => done(await sample()), 'after focus', 30_000).then(() => 'cleared after one Sync focus', () => 'still pending 30 s after one Sync focus');
      if (!nudged.startsWith('cleared')) {
        await edit(page, sceneTitle, ' A line typed while the upload waits.').catch(() => {});
        const landed = async () => { const now = await sample(); return now.confirmed && (now.bytes ?? 0) > before; };
        nudged += await waitFor(landed, 'after an edit', 150_000).then(() => '; a version landed after one more edit', () => '; nothing landed 150 s after one more edit');
      }
      await keep({ versions, nudged });
      const last = samples.at(-1);
      throw new CheckFailed(`${error.message} (pending ${last.pending}, records ${before} -> ${last.bytes} B, stage ${last.stage}; ${nudged})`);
    }
    const landed = samples.find((one) => one.confirmed && (one.bytes ?? 0) > before)?.s;
    const saved = samples.at(-1).s;
    await keep({ landed, saved });
    await openSync(page);
    await page.getByTestId('sync-history-status').filter({ hasText: /^\s*Saved online\s*$/ }).waitFor({ timeout: SYNC });
    return { version, before, after: samples.at(-1).bytes, landed, saved };
  }

  async function watchBook(page) {
    await page.evaluate(() => {
      const seen = { samples: 0, provisional: false, waits: [] };
      const timer = setInterval(() => {
        window.__TAURI_INTERNALS__.invoke('sync_status').then((status) => {
          seen.samples += 1;
          if (status?.book?.provisional) seen.provisional = true;
          const wait = status?.book?.history_wait;
          if (wait && !seen.waits.includes(wait)) seen.waits.push(wait);
        }, () => {});
      }, 250);
      window.__stagingWatch = { seen, stop: () => clearInterval(timer) };
    });
  }

  async function watched(page) {
    return page.evaluate(() => {
      const watch = window.__stagingWatch;
      watch?.stop();
      delete window.__stagingWatch;
      return watch?.seen ?? null;
    });
  }

  async function conflicts(page) {
    await closeSettings(page);
    await press(page.getByTestId('spine-history'));
    await page.getByTestId('history-tab-conflicts').click();
  }

  async function trashOnA() {
    await press(a.page.getByTestId('contents-jump-manuscript'));
    const row = scene(a.page, 'Trash scene');
    await row.hover();
    await press(row.getByTestId('binder-node-menu'));
    await a.page.getByRole('menuitem', { name: 'Move to trash', exact: true }).click();
  }

  async function showTrash(page) {
    await press(page.getByTestId('contents-jump-trash'));
    await trashRow(page).waitFor({ timeout: SYNC });
  }

  async function append(path, line) {
    const text = await readFile(path, 'utf8');
    await writeFile(path, `${text.trimEnd()}\n\n${line}\n`);
  }

  async function launch(app) {
    phase = `launch profile ${app.side.toUpperCase()}`;
    await start(app, { phase, waitFor, UI, CheckFailed });
  }

  const plan = [
    ['Launch and verify the header path', a, async () => {
      await launch(a);
      await verifyStaging(a.page);
      await launch(b);
      phase = 'verify the staging header on B';
      await verifyStaging(b.page);
      return 'Both apps show Staging and Sign up';
    }],
    ['Sign up and save the kit on A', a, () => signUp(a.page)],
    ['Turn on Sync for book 1 on A', a, async () => {
      await closeSettings(a.page);
      const files = await makeBook(a.page, aRoot, title1, fixtures);
      await mkdir(bRoot, { recursive: true });
      await copyFile(join(aRoot, 'kalem.yaml'), join(bRoot, 'kalem.yaml'));
      await cp(join(aRoot, 'manuscript'), join(bRoot, 'manuscript'), { recursive: true });
      a.clashPath = join(aRoot, files['Clash scene']);
      b.clashPath = join(bRoot, files['Clash scene']);
      await edit(a.page, 'Join scene', 'A wrote the joined line.');
      const tree = await ipc(a.page, 'binder_tree');
      await ipc(a.page, 'node_create', { parent: tree.manuscript.id, kind: 'doc', title: 'Only on A' });
      await closeBook(a.page);
      await openBook(a.page, aRoot, title1);
      await syncBook(a.page);
    }],
    ['Sign in on B', b, async () => {
      await closeSettings(b.page);
      await openBook(b.page, bRoot, title1);
      await edit(b.page, 'Join scene', 'B wrote the earlier line.');
      await signIn(b.page);
      await waitFor(async () => (await b.page.getByTestId('sync-device-row').count()) === 2, 'two signed-in devices');
      await b.page.getByText('This device', { exact: true }).waitFor();
    }],
    ['Join B beside its copy and keep both', b, async () => {
      const page = b.page;
      await press(page.getByTestId('sync-book-on'), 'Turn on');
      const joinSheet = page.getByTestId('sync-book-join-sheet');
      await joinSheet.getByText(/^Join this folder to it\? /).waitFor({ timeout: SYNC });
      await assert(!(await page.getByTestId('sync-book-upload-sheet').isVisible()), 'Join showed an upload sheet');
      await press(joinSheet.getByRole('button', { name: 'Join', exact: true }));
      const first = page.getByTestId('sync-first-sync-sheet');
      await first.getByRole('heading', { name: /^This folder already has .* differs?$/ }).waitFor({ timeout: SYNC });
      await press(first.getByRole('button', { name: 'Keep both', exact: true }));
      await readScene(page, 'Join scene', 'A wrote the joined line.');
      await scene(page, 'Only on A').waitFor({ timeout: SYNC });
      await settled(a.page);
      await conflicts(page);
      await page.getByTestId('conflict-row').filter({ hasText: 'Join scene' }).click();
      await page.getByTestId('conflict-view').filter({ hasText: 'B wrote the earlier line.' }).waitFor();
    }],
    ['Turn on online History for book 1 on A', a, async () => {
      await historyOn(a.page);
      const publication = (await bookStatus(a.page))?.history_publication;
      await assert(publication?.enabled === true, 'History is not on in the book status');
    }],
    ['Save a version online on A', a, async () => {
      await edit(a.page, 'History scene', archive1);
      a.archiveBody = await body(a.page, 'History scene');
      await settled(a.page);
      await waitFor(async () => (await body(b.page, 'History scene')) === a.archiveBody, 'B received the archived text');
      const saved = await saveVersionOnline(a.page, `Staging archive ${id}`, 'book1', 'History scene');
      a.archiveVersion = saved.version;
      return `version records ${saved.before} B -> ${saved.after} B; confirmed online after ${saved.landed} s, nothing pending after ${saved.saved} s`;
    }],
    ['Storage shows the online total and version records', a, async () => {
      const lines = [];
      for (const pattern of [/^Online total: (?!not checked yet)/, /^Current book: /, /^Online History: at least .+ in version records/]) {
        lines.push(await storageShows(a.page, pattern));
      }
      return lines.map((line) => line.replace(/\(as of [^)]*\)/, '(as of …)')).join(' | ');
    }],
    ['Newer live text syncs while the archive stays', b, async () => {
      await edit(a.page, 'History scene', live1);
      a.liveBody = await body(a.page, 'History scene');
      await assert(a.liveBody !== a.archiveBody && a.liveBody.includes(live1.trim()), 'the live edit did not change the scene');
      await waitFor(async () => (await body(b.page, 'History scene')) === a.liveBody, 'B received the newer live text');
      await readScene(b.page, 'History scene', live1.trim());
      await settled(a.page);
      return storageShows(a.page, /^Online History: at least .+ in version records/);
    }],
    ['Restore the archived text on A and B gets it', b, async () => {
      const node = await sceneNode(a.page, 'History scene');
      const restored = await ipc(a.page, 'history_restore', { id: node.id, version: a.archiveVersion.id });
      await assert(restored?.version, 'the restore made no new version');
      await waitFor(async () => (await body(a.page, 'History scene')) === a.archiveBody, 'A shows the archived text', SYNC);
      await waitFor(async () => (await body(b.page, 'History scene')) === a.archiveBody, 'B received the restored text');
      await readScene(b.page, 'History scene', archive1);
      await settled(a.page);
    }],
    ['Book 2 shows no online versions', a, async () => {
      await closeBook(a.page);
      await makeBook(a.page, aSecond, title2, ['Download scene']);
      await syncBook(a.page);
      const line = await storageShows(a.page, /^Online History: no versions saved online yet$/);
      await a.page.getByTestId('sync-history-toggle').and(a.page.locator('[aria-checked="false"]')).waitFor();
      return line;
    }],
    ['Save book 2 versions online on A', a, async () => {
      await historyOn(a.page);
      await edit(a.page, 'Download scene', archive2);
      const typed = Date.now();
      await waitFor(async () => {
        const book = await bookStatus(a.page);
        return book?.stage === 'idle' && book.local_pending === false && (book.last_settled ?? 0) > typed;
      }, 'the live write of book 2 settled');
      await settled(a.page);
      const saved = await saveVersionOnline(a.page, `Staging book two ${id}`, 'book2', 'Download scene');
      a.secondVersion = saved.version;
      await edit(a.page, 'Download scene', live2);
      a.secondBody = await body(a.page, 'Download scene');
      await settled(a.page);
      return `version records ${saved.before} B -> ${saved.after} B; confirmed online after ${saved.landed} s, nothing pending after ${saved.saved} s`;
    }],
    ['Get book 2 on B with no local copy', b, async () => {
      await mkdir(bSecond);
      await openSync(b.page);
      const row = b.page.getByTestId('sync-book-row').filter({ hasText: title2 });
      await row.getByText('Not on this device', { exact: true }).waitFor({ timeout: SYNC });
      const button = row.getByRole('button', { name: 'Choose a folder…', exact: true });
      await watchBook(b.page);
      let seen = null;
      try {
        await pickPath(b.page, 'open', bSecond, button);
        await readScene(b.page, 'Download scene', live2.trim());
      } finally {
        seen = await watched(b.page).catch(() => null);
      }
      await waitFor(async () => (await body(b.page, 'Download scene')) === a.secondBody, 'B holds the newer live bytes', UI);
      const records = await storageShows(b.page, /^Online History: at least .+ in version records/);
      const versions = await ipc(b.page, 'history_list', { id: null });
      const fromA = versions.filter((v) => v.kind === 'snapshot' || v.title === a.secondVersion.title ||
        (a.secondVersion.device && v.device === a.secondVersion.device));
      await assert(fromA.length === 0, `B's local History holds ${fromA.length} of A's versions after the fresh download`);
      const own = versions.length === 0 ? 'local History empty'
        : `local History holds ${versions.length} of B's own (${versions.map((v) => `${v.kind}${v.reason ? `/${v.reason}` : ''}`).join(', ')}), none of A's`;
      const provisional = seen ? `provisional ${seen.provisional ? 'seen' : 'not seen'} in ${seen.samples} samples` +
        `${seen.waits.length ? `, History waits ${seen.waits.join('/')}` : ''}` : 'provisional watch lost';
      return `${provisional}; ${records}; ${own}`;
    }],
    ['Edit book 2 on B after the fresh download', a, async () => {
      await edit(b.page, 'Download scene', lateEdit);
      await readScene(a.page, 'Download scene', lateEdit.trim());
    }],
    ['Book 1 shows its online record again', a, async () => {
      await Promise.all([closeBook(a.page), closeBook(b.page)]);
      await Promise.all([openBook(a.page, aRoot, title1), openBook(b.page, bRoot, title1)]);
      await openSync(a.page);
      await a.page.getByTestId('sync-history-toggle').and(a.page.locator('[aria-checked="true"]')).waitFor({ timeout: SYNC });
      return storageShows(a.page, /^Online History: at least .+ in version records/);
    }],
    ['Converge edits A to B and B to A', a, async () => {
      await Promise.all([closeBook(a.page), closeBook(b.page)]);
      await Promise.all([openBook(a.page, aRoot, title1), openBook(b.page, bRoot, title1)]);
      await edit(a.page, 'Join scene', 'Transfer from profile A.');
      await readScene(b.page, 'Join scene', 'Transfer from profile A.');
      await edit(b.page, 'Only on A', 'Transfer from profile B.');
      await readScene(a.page, 'Only on A', 'Transfer from profile B.');
    }],
    ['Force a clash and take theirs', b, async () => {
      await Promise.all([settled(a.page), settled(b.page)]);
      await Promise.all([closeBook(a.page), closeBook(b.page)]);
      const aEdit = 'Concurrent edit from A.';
      const bEdit = 'Concurrent edit from B.';
      await Promise.all([append(a.clashPath, aEdit), append(b.clashPath, bEdit)]);
      await openBook(a.page, aRoot, title1);
      await readScene(a.page, 'Clash scene', aEdit);
      await openBook(b.page, bRoot, title1);
      await conflicts(b.page);
      const row = b.page.getByTestId('conflict-row').filter({ hasText: 'Clash scene' });
      await row.click({ timeout: SYNC });
      const comparison = b.page.getByTestId('conflict-view').filter({ hasText: aEdit }).filter({ hasText: bEdit });
      await comparison.waitFor();
      await press(comparison.getByTestId('conflict-take-theirs'), 'Take theirs');
      const confirm = comparison.getByTestId('conflict-take-theirs-confirm');
      if (await confirm.isVisible()) await press(confirm, 'Take theirs');
      await row.waitFor({ state: 'hidden' });
      await readScene(b.page, 'Clash scene', aEdit);
      await readScene(a.page, 'Clash scene', aEdit);
    }],
    ['Trash on A and restore on B', b, async () => {
      await trashOnA();
      await showTrash(b.page);
      await press(trashRow(b.page).getByTestId('binder-restore'));
      await readScene(b.page, 'Trash scene', 'Synthetic baseline for Trash scene.');
      await readScene(a.page, 'Trash scene', 'Synthetic baseline for Trash scene.');
    }],
    ['Delete permanently and propagate', b, async () => {
      await trashOnA();
      await Promise.all([showTrash(a.page), showTrash(b.page)]);
      const row = trashRow(a.page);
      await row.hover();
      await press(row.getByTestId('binder-trash-menu'));
      await a.page.getByRole('menuitem', { name: 'Delete permanently', exact: true }).click();
      await press(a.page.getByTestId('confirm-ok'), 'Delete permanently');
      await a.page.getByText('Deleted permanently. History keeps a copy.', { exact: true }).waitFor();
      await Promise.all([a.page, b.page].map(async (page) => {
        await trashRow(page).waitFor({ state: 'hidden', timeout: SYNC });
        await settled(page);
        await press(page.getByTestId('contents-jump-manuscript'));
        await scene(page, 'Trash scene').waitFor({ state: 'hidden' });
      }));
    }],
    ['Sign out on B', b, async () => {
      await openSync(b.page);
      await b.page.evaluate(() => {
        document.querySelector('[data-testid="sync-signout-button"]')?.scrollIntoView({ block: 'center', behavior: 'instant' });
      });
      await press(b.page.getByTestId('sync-signout-button'), 'Sign out');
      await b.page.getByRole('heading', { name: 'Sign out of Sync?', exact: true }).waitFor();
      await press(b.page.getByTestId('confirm-ok'), 'Sign out');
      await b.page.getByText('Signed out.', { exact: true }).waitFor({ timeout: SYNC });
      await b.page.getByRole('button', { name: 'Sign in', exact: true }).waitFor();
      await openSync(a.page);
      await waitFor(async () => (await a.page.getByTestId('sync-device-row').count()) === 1, 'B removed from device list');
    }],
  ];

  async function takeScreenshot(app, stepNumber) {
    const page = app.page;
    if (!page || page.isClosed()) return null;
    const masks = ['sync-signup', 'sync-kit-paper', 'sync-signin', 'sync-delete-sheet', 'sync-device-row'];
    const filename = `${String(stepNumber).padStart(2, '0')}-${app.side}.png`;
    await screenshot(page, join(output, filename), masks);
    return filename;
  }

  async function keepBinderDom(app, stepNumber) {
    const page = app.page;
    if (!page || page.isClosed()) return;
    try {
      const summary = await page.evaluate(() => {
        function inspect(element) {
          const style = getComputedStyle(element);
          return {
            box: element.getBoundingClientRect().toJSON(),
            opacity: style.opacity,
            visibility: style.visibility,
            display: style.display,
            transform: style.transform,
            contentVisibility: style.contentVisibility,
            runningAnimations: element.getAnimations().filter((animation) => animation.playState === 'running').length,
          };
        }
        function section(testId, rowSelector) {
          const root = document.querySelector(`[data-testid="${testId}"]`);
          if (!root) return null;
          return {
            ...inspect(root),
            treeitemCount: root.querySelectorAll('[role="treeitem"]').length,
            chunks: [...root.querySelectorAll('.chunk')].map(inspect),
            rows: [...root.querySelectorAll(rowSelector)].map((row) => ({
              title: row.querySelector('.lbl')?.textContent,
              ...inspect(row),
            })),
          };
        }
        return {
          manuscript: section('binder-tree', '[role="treeitem"]'),
          trash: section('binder-trash', '[data-testid="binder-trash-node"]'),
        };
      });
      const text = JSON.stringify(summary, null, 2).replaceAll(login, '[redacted]').replaceAll(password, '[redacted]');
      await writeFile(join(output, `${String(stepNumber).padStart(2, '0')}-${app.side}-binder-dom.json`), text);
    } catch (error) {
      console.error(`[binder DOM] ${String(error?.message ?? error).split('\n')[0]}`);
    }
  }

  async function keepStatus(app, stepNumber) {
    const page = app.page;
    if (!page || page.isClosed()) return;
    for (const [suffix, wait] of [['now', 0], ['later', 20_000]]) {
      await delay(wait);
      try {
        const status = await ipc(page, 'sync_status', {}, true);
        const text = JSON.stringify(status, null, 1).replaceAll(login, '[redacted]').replaceAll(password, '[redacted]');
        await writeFile(join(output, `${String(stepNumber).padStart(2, '0')}-${app.side}-sync-${suffix}.json`), text);
      } catch (error) {
        console.error(`[sync status] ${String(error?.message ?? error).split('\n')[0]}`);
      }
    }
  }

  async function step([name, app, run], blocked = false) {
    const start = performance.now();
    const row = { step: name, status: blocked ? 'BLOCKED' : 'PASS', seconds: 0 };
    phase = name;
    if (!blocked) {
      try {
        row.detail = await run();
      } catch (error) {
        const message = String(error?.message ?? error)
          .replaceAll(login, '[redacted]').replaceAll(password, '[redacted]');
        console.error(`[${name}] ${message.split('\n').slice(0, 6).join('\n')}`);
        row.status = 'FAIL';
        row.detail = error instanceof CheckFailed ? error.message : `${phase} failed or timed out`;
      }
      try {
        if (row.status === 'FAIL' && !signupRefused && app.side) {
          await Promise.all([keepBinderDom(a, rows.length + 1), keepBinderDom(b, rows.length + 1)]);
        }
        row.screenshot = await takeScreenshot(app, rows.length + 1);
        if (row.status === 'FAIL' && !signupRefused) {
          const peer = diagnosePeer && app.side ? (app === a ? b : a) : null;
          await Promise.all([
            keepStatus(app, rows.length + 1),
            peer && takeScreenshot(peer, rows.length + 1).then(() => keepStatus(peer, rows.length + 1)),
          ]);
        }
      } catch {
        row.status = 'FAIL';
        row.detail = [row.detail, 'screenshot failed'].filter(Boolean).join('. ');
      }
    }
    row.seconds = ((performance.now() - start) / 1000).toFixed(1);
    rows.push(row);
    console.log(`${row.status} ${name} (${row.seconds} s)${row.detail ? ` | ${row.detail}` : ''}`);
    return row.status === 'PASS';
  }

  const started = performance.now();
  try {
    let blocked = false;
    for (const entry of plan) {
      if (!(await step(entry, blocked || signal?.aborted))) blocked = true;
    }
  } finally {
    await step(['Delete the staging account on A', a, async () => {
      const cancel = a.page.getByTestId('sync-signup-cancel');
      if (await cancel.isVisible() && await cancel.isEnabled()) await cancel.click();
      const { finishSent, refused } = await a.page.evaluate(() => {
        const signup = window.__stagingSignup;
        signup.stop();
        return { finishSent: signup.finishSent, refused: signup.refused };
      });
      if (refused) return 'Staging refused trial creation';
      if (!finishSent) return 'No account creation request was sent';
      const result = await deleteAccount(a.page);
      accountDeleted = result !== 'generated credentials have no account on staging';
      return result;
    }], !signupSubmitted);
    await unlink(kitPath).catch((error) => {
      if (error.code !== 'ENOENT') rows.push({ step: 'Remove the temporary kit', status: 'FAIL', seconds: '0.0' });
    });
    const closed = await Promise.allSettled([stop(a), stop(b)]);
    if (closed.some((result) => result.status === 'rejected')) {
      rows.push({ step: 'Close the test apps', status: 'FAIL', seconds: '0.0' });
    }
    await step(['Remove staging profiles and credentials', {}, cleanup]);
  }

  const seconds = ((performance.now() - started) / 1000).toFixed(1);
  const ok = rows.every((row) => row.status === 'PASS');
  console.log('\n| Step | Result | Time (s) |\n| --- | --- | ---: |');
  for (const row of rows) console.log(`| ${row.step} | ${row.status} | ${row.seconds} |`);
  console.log(`Total: ${seconds} s`);
  await writeFile(join(output, 'report.json'), JSON.stringify({ seconds, accountDeleted, rows }, null, 2));
  console.log(`RESULT: ${ok ? 'PASS' : 'FAIL'}`);
  process.exitCode = ok ? 0 : 1;
}
