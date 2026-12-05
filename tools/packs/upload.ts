import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline/promises';

import { verifyMinisign } from '../../scripts/release';
import { rcloneEnv } from '../../scripts/release-upload';

const BASE = 'https://dl.kalem.ink/packs';
const REQUIRED_PACKS = ['en-thesaurus', 'en-grammar', 'id-thesaurus', 'id-grammar'] as const;
const REAL_PUBKEY_SOURCE = 'src-tauri/tauri.conf.json';
const TEST_KEYS = ['src-tauri/tests/fixtures/update/test.key.pub', 'src-tauri/tests/fixtures/update/foreign.key.pub'];

interface ManifestEntry {
  version: string;
  url: string;
  signature: string;
  bytes: number;
}

interface PackManifest {
  packs: Record<string, ManifestEntry>;
}

async function main(argv: string[]): Promise<number> {
  const dirArg = argv.find((a) => !a.startsWith('--'));
  if (!dirArg || !existsSync(dirArg)) {
    throw new Error('pass the built packs directory (e.g. src-tauri/target/packs-out)');
  }
  const dir = resolve(dirArg);
  const go = argv.includes('--go');
  const realPub = JSON.parse(readFileSync(REAL_PUBKEY_SOURCE, 'utf8')).plugins.updater.pubkey as string;
  const testPubs = TEST_KEYS.map((k) => readFileSync(k, 'utf8').trim());
  if (testPubs.includes(realPub.trim())) throw new Error('real pubkey is a test key');

  const manifestPath = join(dir, 'packs.json');
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8')) as PackManifest;
  const entries = Object.entries(manifest.packs);
  if (!entries.length) throw new Error('packs.json lists no packs');
  for (const id of REQUIRED_PACKS) {
    if (!manifest.packs[id]) {
      throw new Error(`packs.json is missing required pack "${id}" (build all packs or merge with existing manifest)`);
    }
  }

  const uploads: { file: string; key: string; url: string; contentType: string; remoteMatches?: boolean }[] = [];
  for (const [id, entry] of entries) {
    const file = `${id}_${entry.version}.zip`;
    const filePath = join(dir, file);
    const expectedUrl = `${BASE}/${id}/${entry.version}/${file}`;
    if (entry.url !== expectedUrl) throw new Error(`${id}: url ${entry.url} != ${expectedUrl}`);
    if (!existsSync(filePath)) {
      const res = await fetch(expectedUrl);
      if (!res.ok) throw new Error(`missing local ${file} and remote ${expectedUrl} returned ${res.status}`);
      const remoteBytes = Buffer.from(await res.arrayBuffer());
      const verified = verifyMinisign(realPub, entry.signature, remoteBytes);
      if (!verified.ok) throw new Error(`remote ${file}: signature failed (${verified.why})`);
      if (verified.trusted.file !== file || verified.trusted.version !== entry.version) {
        throw new Error(`remote ${file}: trusted comment mismatch`);
      }
      uploads.push({ file: '', key: `packs/${id}/${entry.version}/${file}`, url: expectedUrl, contentType: 'application/zip', remoteMatches: true });
      continue;
    }
    const bytes = readFileSync(filePath);
    const verified = verifyMinisign(realPub, entry.signature, bytes);
    if (!verified.ok) throw new Error(`${file}: signature failed (${verified.why})`);
    if (verified.trusted.file !== file || verified.trusted.version !== entry.version) {
      throw new Error(`${file}: trusted comment mismatch`);
    }
    uploads.push({
      file: filePath,
      key: `packs/${id}/${entry.version}/${file}`,
      url: expectedUrl,
      contentType: 'application/zip',
    });
  }

  for (const u of uploads) {
    if (u.remoteMatches) {
      console.log(`keep-live    ${u.key}  (verified on ${u.url})`);
    } else {
      console.log(`put          ${u.key}  (Cache-Control: public, max-age=31536000, immutable)`);
      console.log(`verify       ${u.url}`);
    }
  }
  console.log('put-manifest packs.json  (Cache-Control: no-cache; Content-Type: application/json)');

  if (!go) {
    console.log('dry run: nothing uploaded (pass --go after user approval)');
    return 0;
  }

  const rl = createInterface({ input: process.stdin, output: process.stdout });
  const answer = (await rl.question('Type "packs" to upload to R2: ')).trim();
  rl.close();
  if (answer !== 'packs') throw new Error('confirmation did not match; aborted');

  const env = { ...process.env, ...rcloneEnv(join(homedir(), '.config/kalem/release.env')) };
  const bucket = env.KALEM_R2_BUCKET as string;
  const rclone = (args: string[]) => {
    const r = spawnSync('rclone', args, { env, stdio: ['ignore', 'inherit', 'inherit'] });
    if (r.status !== 0) throw new Error(`rclone ${args[0]} failed (${r.status})`);
  };

  for (const u of uploads) {
    if (u.remoteMatches) continue;
    rclone([
      'copyto',
      '--immutable',
      u.file,
      `R2:${bucket}/${u.key}`,
      '--header-upload',
      'Cache-Control: public, max-age=31536000, immutable',
      '--header-upload',
      `Content-Type: ${u.contentType}`,
    ]);
    const res = await fetch(u.url);
    const got = createHash('sha256').update(Buffer.from(await res.arrayBuffer())).digest('hex');
    const want = createHash('sha256').update(readFileSync(u.file)).digest('hex');
    if (!res.ok || got !== want) throw new Error(`read-back verification failed for ${u.url}`);
  }
  rclone([
    'copyto',
    manifestPath,
    `R2:${bucket}/packs.json`,
    '--header-upload',
    'Cache-Control: no-cache',
    '--header-upload',
    'Content-Type: application/json',
  ]);
  console.log('uploaded packs and packs.json');
  return 0;
}

if (import.meta.main) {
  main(process.argv.slice(2)).then(
    (code) => process.exit(code),
    (err) => {
      console.error(String(err instanceof Error ? err.message : err));
      process.exit(1);
    },
  );
}
