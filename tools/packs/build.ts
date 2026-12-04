import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { verifyMinisign } from '../../scripts/release';

const DEFAULT_OUT = 'src-tauri/target/packs-out';
const DEFAULT_BASE = 'https://dl.kalem.ink/packs';
const OEWN_VERSION = '2025.1';
const OEWN_URL = 'https://github.com/globalwordnet/english-wordnet/releases/download/2025-edition/english-wordnet-2025-json.zip';
const GRAMMAR_VERSION = '3.2.0';
const TEST_KEY = 'src-tauri/tests/fixtures/update/test.key';
const REAL_PUBKEY_SOURCE = 'src-tauri/tauri.conf.json';

interface BuiltPack {
  id: 'en-thesaurus' | 'en-grammar';
  version: string;
  file: string;
  path: string;
  bytes: number;
  sha256: string;
  signature?: string;
}

function argValue(argv: string[], flag: string): string | null {
  const idx = argv.indexOf(flag);
  return idx >= 0 && argv[idx + 1] && !argv[idx + 1].startsWith('--') ? argv[idx + 1] : null;
}

function run(cmd: string, args: string[], opts?: { cwd?: string; env?: NodeJS.ProcessEnv }): void {
  const res = spawnSync(cmd, args, {
    cwd: opts?.cwd,
    env: opts?.env ?? process.env,
    stdio: 'inherit',
  });
  if (res.status !== 0) {
    throw new Error(`${cmd} ${args.join(' ')} failed with exit ${res.status ?? 1}`);
  }
}

function sha256Of(path: string): string {
  return createHash('sha256').update(readFileSync(path)).digest('hex');
}

function buildThesaurusPack(outDir: string, oewnZip: string): BuiltPack {
  if (!existsSync(oewnZip)) {
    mkdirSync(join(outDir, 'cache'), { recursive: true });
    run('curl', ['-fsSL', '-o', oewnZip, OEWN_URL]);
  }
  const file = `en-thesaurus_${OEWN_VERSION}.zip`;
  const dest = join(outDir, file);
  const py = `
import json, sys, zipfile
src, dest = sys.argv[1], sys.argv[2]
zf = zipfile.ZipFile(src)
names = zf.namelist()
entry_files = [n for n in names if 'entries-' in n and n.endswith('.json')]
syn_files = [n for n in names if ('noun.' in n or 'verb.' in n or 'adj.' in n or 'adv.' in n) and n.endswith('.json')]

raw_synsets = {}
for fn in syn_files:
    for sid, s in json.loads(zf.read(fn)).items():
        pos = s.get('partOfSpeech', '')
        members = s.get('members', [])
        defs = s.get('definition', [])
        gloss = defs[0] if defs else ''
        similar = s.get('similar', [])
        raw_synsets[sid] = (pos, members, gloss, similar)

sense_to_lemma = {}
syn_ants = {}
for fn in entry_files:
    for lemma, pos_map in json.loads(zf.read(fn)).items():
        for pos, info in pos_map.items():
            for sense in info.get('sense', []):
                sid = sense.get('id')
                if sid:
                    sense_to_lemma[sid] = lemma

for fn in entry_files:
    for lemma, pos_map in json.loads(zf.read(fn)).items():
        for pos, info in pos_map.items():
            for sense in info.get('sense', []):
                syn_id = sense.get('synset')
                for ant in sense.get('antonym', []):
                    al = sense_to_lemma.get(ant)
                    if syn_id and al:
                        syn_ants.setdefault(syn_id, set()).add(al)

sid_to_idx = {sid: idx for idx, sid in enumerate(raw_synsets.keys())}
syn_list = []
idx_map = {}
for idx, (sid, (pos, members, gloss, similar)) in enumerate(raw_synsets.items()):
    ants = sorted(syn_ants.get(sid, ()))
    sim_idx = [sid_to_idx[s] for s in similar if s in sid_to_idx]
    if sim_idx:
        entry = [pos, members, gloss, ants, sim_idx]
    elif ants:
        entry = [pos, members, gloss, ants]
    else:
        entry = [pos, members, gloss]
    syn_list.append(entry)
    for m in members:
        idx_map.setdefault(m.lower(), []).append(idx)

payload = json.dumps({'v': 1, 's': syn_list, 'i': idx_map}, separators=(',', ':'), ensure_ascii=False).encode('utf-8')
with zipfile.ZipFile(dest, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as out:
    out.writestr('thesaurus.json', payload)
print(f'en-thesaurus: {len(syn_list)} synsets, {len(idx_map)} lemmas, {len(payload)/1024/1024:.2f} MiB raw')
`;
  run('python3', ['-c', py, oewnZip, dest]);
  return {
    id: 'en-thesaurus',
    version: OEWN_VERSION,
    file,
    path: dest,
    bytes: statSync(dest).size,
    sha256: sha256Of(dest),
  };
}

function buildGrammarPack(outDir: string): BuiltPack {
  const crateDir = resolve('tools/packs/harper-wasm');
  const targetDir = resolve('src-tauri/target/harper-wasm-build');
  run(
    'cargo',
    ['build', '--release', '--target', 'wasm32-unknown-unknown'],
    { cwd: crateDir, env: { ...process.env, CARGO_TARGET_DIR: targetDir } },
  );
  const wasmPath = join(targetDir, 'wasm32-unknown-unknown/release/kalem_harper_wasm.wasm');
  const file = `en-grammar_${GRAMMAR_VERSION}.zip`;
  const dest = join(outDir, file);
  const py = `
import sys, zipfile
src, dest = sys.argv[1], sys.argv[2]
with open(src, 'rb') as f:
    raw = f.read()
with zipfile.ZipFile(dest, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as out:
    out.writestr('kalem_harper.wasm', raw)
print(f'en-grammar: {len(raw)/1024/1024:.2f} MiB raw wasm')
`;
  run('python3', ['-c', py, wasmPath, dest]);
  return {
    id: 'en-grammar',
    version: GRAMMAR_VERSION,
    file,
    path: dest,
    bytes: statSync(dest).size,
    sha256: sha256Of(dest),
  };
}

function signPack(pack: BuiltPack, keyPath: string, testKey: boolean, pubkey: string): string {
  const env: NodeJS.ProcessEnv = {};
  for (const [k, v] of Object.entries(process.env)) {
    if (!k.startsWith('TAURI_SIGNING_') && k !== 'TAURI_CONFIG') env[k] = v;
  }
  if (testKey) {
    env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = '';
  } else if (!process.stdin.isTTY) {
    throw new Error('real key signing requires an interactive terminal (TTY)');
  }
  run('bun', ['x', 'tauri', 'signer', 'sign', '--app-version', pack.version, '-f', keyPath, pack.path], { env });
  const sigText = readFileSync(`${pack.path}.sig`, 'utf8').trim();
  const verified = verifyMinisign(pubkey, sigText, readFileSync(pack.path));
  if (!verified.ok) throw new Error(`signature verification failed for ${pack.file}: ${verified.why}`);
  if (verified.trusted.file !== pack.file || verified.trusted.version !== pack.version) {
    throw new Error(`trusted comment mismatch for ${pack.file}: ${JSON.stringify(verified.trusted)}`);
  }
  return sigText;
}

function main(argv: string[]): void {
  const outDir = resolve(argValue(argv, '--out') ?? DEFAULT_OUT);
  const base = (argValue(argv, '--base') ?? DEFAULT_BASE).replace(/\/$/, '');
  const oewnZip = resolve(argValue(argv, '--oewn') ?? join(outDir, 'cache/english-wordnet-2025-json.zip'));
  const only = argValue(argv, '--only');
  const testKey = argv.includes('--test-key');
  const keyArg = argValue(argv, '--key');

  mkdirSync(outDir, { recursive: true });
  const built: BuiltPack[] = [];
  if (!only || only === 'en-thesaurus') built.push(buildThesaurusPack(outDir, oewnZip));
  if (!only || only === 'en-grammar') built.push(buildGrammarPack(outDir));

  if (testKey || keyArg) {
    const keyPath = resolve(testKey ? TEST_KEY : keyArg!);
    const pubkey = testKey
      ? readFileSync(`${TEST_KEY}.pub`, 'utf8').trim()
      : (JSON.parse(readFileSync(REAL_PUBKEY_SOURCE, 'utf8')).plugins.updater.pubkey as string);
    for (const pack of built) {
      pack.signature = signPack(pack, keyPath, testKey, pubkey);
    }
  }

  const manifestPath = join(outDir, 'packs.json');
  const manifest: { packs: Record<string, { version: string; url: string; signature: string; bytes: number }> } =
    only && existsSync(manifestPath)
      ? (JSON.parse(readFileSync(manifestPath, 'utf8')) as {
          packs: Record<string, { version: string; url: string; signature: string; bytes: number }>;
        })
      : { packs: {} };
  for (const pack of built) {
    manifest.packs[pack.id] = {
      version: pack.version,
      url: `${base}/${pack.id}/${pack.version}/${pack.file}`,
      signature: pack.signature ?? '',
      bytes: pack.bytes,
    };
  }
  writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
  const sums = built
    .slice()
    .sort((a, b) => a.file.localeCompare(b.file))
    .map((p) => `${p.sha256}  ${p.file}\n`)
    .join('');
  writeFileSync(join(outDir, 'SHA256SUMS'), sums);

  for (const pack of built) {
    console.log(`${pack.id}: ${pack.file} (${(pack.bytes / 1024 / 1024).toFixed(2)} MiB) ${pack.signature ? 'signed' : 'unsigned'}`);
  }
}

if (import.meta.main) {
  main(process.argv.slice(2));
}
