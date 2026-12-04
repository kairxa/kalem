import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { lstat, mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { cleanupLinuxProfiles, cleanupStagingProfiles } from './staging-profile-cleanup.mjs';

test('cleans the two profiles and selects only credentials owned by the run', async () => {
  const env = { LOCALAPPDATA: 'local', APPDATA: 'roaming' };
  const a = '/staging/one/token.kalem-sync-staging-staging-e2e-abcd1234-a';
  const b = '/staging/two/account-key.kalem-sync-staging-staging-e2e-abcd1234-b';
  const untouched = [
    '/staging/one/token.kalem-sync-staging-staging-e2e-abcd1235-a',
    '/staging/one/token.kalem-sync-staging-staging-e2e-abcd1234-alt',
    'one/token.kalem-sync-staging-staging-e2e-abcd1234-a',
  ];
  const calls = [];
  const files = [];
  const remove = async (...args) => files.push(args);
  const execute = (program, args, options) => {
    calls.push(program);
    if (program === 'cmdkey.exe') {
      if (args.some((arg) => arg.startsWith('/delete:/'))) {
        throw new Error('The command line parameters are incorrect.');
      }
      assert.deepEqual(args, ['/list']);
      return [a, b, ...untouched].map((target) => `    Target: LegacyGeneric:target=${target}\r\n`).join('');
    }
    assert.equal(program, 'powershell.exe');
    assert.equal(args.at(-2), '-EncodedCommand');
    const command = Buffer.from(args.at(-1), 'base64').toString('utf16le');
    assert.match(command, /CredDeleteW/);
    assert.match(command, /::Delete\(\$target, 1, 0\)/);
    for (const target of [a, b, ...untouched]) {
      assert.ok(!command.includes(target) && args.every((arg) => !arg.includes(target)));
    }
    assert.deepEqual(readFileSync(options.env.KALEM_STAGING_CREDENTIAL_TARGETS, 'utf8').split('\n'), [a, b]);
  };
  await cleanupStagingProfiles('abcd1234', { env, remove, execute });
  const app = 'ink.kalem.staging';
  const profiles = ['staging-e2e-abcd1234-a', 'staging-e2e-abcd1234-b'];
  assert.deepEqual(files, [
    ...profiles.map((profile) => [join('local', app, 'profiles', profile), { recursive: true, force: true, maxRetries: 20, retryDelay: 250 }]),
    ...profiles.flatMap((profile) =>
      ['device-', 'recent-', '.window-state-'].map((prefix) => [join('roaming', app, `${prefix}${profile}.json`), { force: true }]),
    ),
  ]);
  assert.deepEqual(calls, ['cmdkey.exe', 'powershell.exe']);
  await assert.rejects(cleanupStagingProfiles('../other', { env, remove, execute }), /Invalid staging run id/);
});

test('reports the error codes of failed operations and still runs the others', async () => {
  const env = { LOCALAPPDATA: 'local', APPDATA: 'roaming' };
  const removed = [];
  const remove = async (path) => {
    if (path.endsWith('staging-e2e-abcd1234-b')) throw Object.assign(new Error(`busy: ${path}`), { code: 'EBUSY' });
    removed.push(path);
  };
  const execute = () => '';
  await assert.rejects(
    cleanupStagingProfiles('abcd1234', { env, remove, execute }),
    (error) => error.message === '1 staging cleanup operations failed (EBUSY)',
  );
  assert.equal(removed.length, 7);
});

test('Linux removes both exact profiles and the private keyring while preserving a neighboring run', async (t) => {
  const root = await mkdtemp(join(tmpdir(), 'kalem-linux-cleanup-test-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  const env = { XDG_DATA_HOME: join(root, 'data'), XDG_CONFIG_HOME: join(root, 'config') };
  const data = join(env.XDG_DATA_HOME, 'ink.kalem.staging');
  const config = join(env.XDG_CONFIG_HOME, 'ink.kalem.staging');
  const keyring = join(root, 'private-keyring');
  const ours = ['a', 'b'].flatMap((side) => {
    const profile = `staging-e2e-abcd1234-${side}`;
    return [
      join(data, 'profiles', profile, 'sync', 'state.json'),
      join(data, `device-${profile}.json`),
      join(data, `recent-${profile}.json`),
      join(config, `.window-state-${profile}.json`),
    ];
  });
  const neighbor = join(data, 'profiles', 'staging-e2e-abcd1235-a', 'sync', 'state.json');
  for (const path of [...ours, neighbor, join(keyring, 'data', 'login.keyring')]) {
    await mkdir(dirname(path), { recursive: true });
    await writeFile(path, '{}');
  }
  await cleanupLinuxProfiles('abcd1234', keyring, env);
  for (const path of [...ours, keyring]) await assert.rejects(lstat(path), { code: 'ENOENT' });
  assert.ok((await lstat(neighbor)).isFile());
});
