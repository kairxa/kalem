import { execFileSync } from 'node:child_process';
import { lstat, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { isAbsolute, join } from 'node:path';

const appId = 'ink.kalem.staging';

function runProfiles(id) {
  if (!/^[A-Za-z0-9]{8}$/.test(id)) throw new Error('Invalid staging run id');
  return ['a', 'b'].map((side) => `staging-e2e-${id}-${side}`);
}

function profileDirs(data, profiles) {
  return profiles.map((profile) => join(data, appId, 'profiles', profile));
}

function profileFiles(base, profiles, prefixes) {
  return profiles.flatMap((profile) =>
    prefixes.map((prefix) => join(base, appId, `${prefix}${profile}.json`)),
  );
}

async function checkedCleanup(operations) {
  const results = await Promise.allSettled(operations);
  const failed = results.filter((result) => result.status === 'rejected');
  if (failed.length) {
    const codes = failed.map((result) => result.reason?.code ?? 'error').join(', ');
    throw new Error(`${failed.length} staging cleanup operations failed (${codes})`);
  }
  return 'Removed local artifacts for both test profiles';
}

const deleteGenericCredentials = `
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;

public static class StagingCredentials {
    [DllImport("advapi32.dll", EntryPoint = "CredDeleteW", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool Delete(string target, uint type, uint flags);
}
'@
$failed = @()
foreach ($target in [IO.File]::ReadAllLines($env:KALEM_STAGING_CREDENTIAL_TARGETS)) {
    if (![StagingCredentials]::Delete($target, 1, 0)) {
        $code = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
        if ($code -ne 1168) { $failed += $code }
    }
}
if ($failed.Count) { throw "CredDeleteW failed ($($failed -join ', '))" }
`;

async function cleanWindowsCredentials(profiles, execute) {
  const options = { encoding: 'utf8', timeout: 5_000, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] };
  const targets = execute('cmdkey.exe', ['/list'], options).split(/\r?\n/)
    .flatMap((line) => line.match(/LegacyGeneric:target=(\S+)\s*$/i)?.[1] ?? []);
  const ours = targets.filter((target) =>
    target.startsWith('/staging/') && profiles.some((profile) => target.endsWith(`.kalem-sync-staging-${profile}`)),
  );
  if (!ours.length) return;
  const temp = await mkdtemp(join(tmpdir(), 'kalem-staging-credentials-'));
  const file = join(temp, 'targets.txt');
  try {
    await writeFile(file, ours.join('\n'), { mode: 0o600 });
    const command = Buffer.from(deleteGenericCredentials, 'utf16le').toString('base64');
    execute('powershell.exe', ['-NoProfile', '-NonInteractive', '-EncodedCommand', command], {
      ...options,
      timeout: 20_000,
      env: { ...process.env, KALEM_STAGING_CREDENTIAL_TARGETS: file },
    });
  } finally {
    await rm(temp, { recursive: true, force: true });
  }
}

export async function cleanupStagingProfiles(id, { env = process.env, remove = rm, execute = execFileSync } = {}) {
  const profiles = runProfiles(id);
  if (!env.LOCALAPPDATA || !env.APPDATA) throw new Error('Windows app data folders are unavailable');
  const directories = profileDirs(env.LOCALAPPDATA, profiles);
  const files = profileFiles(env.APPDATA, profiles, ['device-', 'recent-', '.window-state-']);
  return checkedCleanup([
    ...directories.map((dir) => remove(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 })),
    ...files.map((file) => remove(file, { force: true })),
    cleanWindowsCredentials(profiles, execute),
  ]);
}

export async function cleanupLinuxProfiles(id, keyring, env = process.env) {
  const profiles = runProfiles(id);
  const data = isAbsolute(env.XDG_DATA_HOME ?? '') ? env.XDG_DATA_HOME : join(homedir(), '.local', 'share');
  const config = isAbsolute(env.XDG_CONFIG_HOME ?? '') ? env.XDG_CONFIG_HOME : join(homedir(), '.config');
  const entries = [
    ...profileDirs(data, profiles).map((path) => [path, true]),
    [keyring, true],
    ...profileFiles(data, profiles, ['device-', 'recent-']).map((path) => [path, false]),
    ...profileFiles(config, profiles, ['device-', 'recent-', '.window-state-']).map((path) => [path, false]),
  ];
  return checkedCleanup(entries.map(async ([path, recursive]) => {
    await rm(path, { recursive, force: true });
    try {
      await lstat(path);
    } catch (error) {
      if (error.code === 'ENOENT') return;
      throw error;
    }
    throw new Error('A run artifact remains');
  }));
}
