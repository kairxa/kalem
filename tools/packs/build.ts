import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, renameSync, statSync, unlinkSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { verifyMinisign } from '../../scripts/release';

const DEFAULT_OUT = 'src-tauri/target/packs-out';
const DEFAULT_BASE = 'https://dl.kalem.ink/packs';
const OEWN_VERSION = '2025.1';
const OEWN_URL = 'https://github.com/globalwordnet/english-wordnet/releases/download/2025-edition/english-wordnet-2025-json.zip';
const GRAMMAR_VERSION = '3.2.0';
const ID_THESAURUS_VERSION = '2026.1';
const OMW_ID_URL = 'https://github.com/omwn/omw-data/releases/download/v2.0/omw-id-2.0.tar.xz';
const OMW_ID_SHA256 = '54a01d197fcf29e3127bc60ea0d5067b3386439d6e1099a3530fcbae0d8154fc';
const ID_CURATED_PATH = 'tools/packs/id-thesaurus-curated.json';
const ID_GRAMMAR_VERSION = '1.0.0';
const ID_GRAMMAR_RULES_PATH = 'tools/packs/id-grammar-rules.json';
const TEST_KEY = 'src-tauri/tests/fixtures/update/test.key';
const REAL_PUBKEY_SOURCE = 'src-tauri/tauri.conf.json';

type PackId = 'en-thesaurus' | 'en-grammar' | 'id-thesaurus' | 'id-grammar';

interface BuiltPack {
  id: PackId;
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
    zi = zipfile.ZipInfo('thesaurus.json', date_time=(2026, 1, 1, 0, 0, 0))
    zi.compress_type = zipfile.ZIP_DEFLATED
    out.writestr(zi, payload)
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
    zi = zipfile.ZipInfo('kalem_harper.wasm', date_time=(2026, 1, 1, 0, 0, 0))
    zi.compress_type = zipfile.ZIP_DEFLATED
    out.writestr(zi, raw)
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

function buildIdThesaurusPack(outDir: string, omwIdTar: string): BuiltPack {
  if (!existsSync(omwIdTar)) {
    mkdirSync(join(outDir, 'cache'), { recursive: true });
    const tmp = `${omwIdTar}.tmp`;
    run('curl', ['-fsSL', '-o', tmp, OMW_ID_URL]);
    const gotSha = sha256Of(tmp);
    if (gotSha !== OMW_ID_SHA256) {
      try {
        unlinkSync(tmp);
      } catch {
      }
      throw new Error(`downloaded omw-id SHA-256 mismatch: got ${gotSha}, expected ${OMW_ID_SHA256}`);
    }
    renameSync(tmp, omwIdTar);
  }
  const gotSha = sha256Of(omwIdTar);
  if (gotSha !== OMW_ID_SHA256) {
    throw new Error(
      `cached omw-id SHA-256 mismatch at ${omwIdTar}: got ${gotSha}, expected ${OMW_ID_SHA256} (delete the cached file and re-run)`,
    );
  }
  const curatedPath = resolve(ID_CURATED_PATH);
  const file = `id-thesaurus_${ID_THESAURUS_VERSION}.zip`;
  const dest = join(outDir, file);
  const py = `
import json, sys, tarfile, zipfile
import xml.etree.ElementTree as ET

omw_tar, curated_path, dest = sys.argv[1], sys.argv[2], sys.argv[3]
curated = json.load(open(curated_path, encoding='utf-8'))

syn_list = []
idx_map = {}

def add_index(lemma, sid):
    key = lemma.strip().lower()
    if not key:
        return
    bucket = idx_map.setdefault(key, [])
    if sid not in bucket:
        bucket.append(sid)

# 1. Handcrafted literary nuance layer first so register + shade notes lead lookups.
VALID_POS = {'n', 'v', 'a', 'r'}
VALID_REG = {'baku', 'sastra', 'percakapan'}
for idx, item in enumerate(curated['synsets']):
    pos = item['pos']
    if pos not in VALID_POS:
        raise ValueError(f'curated synset {idx}: invalid pos {pos!r}')
    reg = item['register']
    if reg not in VALID_REG:
        raise ValueError(f'curated synset {idx}: invalid register {reg!r}')
    members = [m.strip() for m in item['members'] if m.strip()]
    gloss = item['gloss'].strip()
    ants = [a.strip() for a in item.get('antonyms', []) if a.strip()]
    nuance = item.get('nuance', '').strip()
    if not members or not gloss:
        raise ValueError(f'curated synset {idx}: empty members or gloss')
    sid = len(syn_list)
    syn_list.append([pos, members, gloss, ants, [], reg, nuance])
    for m in members:
        add_index(m, sid)

curated_count = len(syn_list)

# 2. Wordnet Bahasa (MIT, linked to Princeton WordNet 3.0) baseline underneath.
with tarfile.open(omw_tar, 'r:xz') as tf:
    xml_bytes = tf.extractfile('omw-id/omw-id.xml').read()
    license_bytes = tf.extractfile('omw-id/LICENSE').read()

root = ET.fromstring(xml_bytes)
lex = root.find('Lexicon')
if lex is None:
    raise ValueError('omw-id.xml missing Lexicon')

sense_to_lemma = {}
for entry in lex.findall('LexicalEntry'):
    lemma_el = entry.find('Lemma')
    if lemma_el is None:
        continue
    written = (lemma_el.attrib.get('writtenForm') or '').replace('_', ' ').strip()
    if not written:
        continue
    for sense in entry.findall('Sense'):
        sid = sense.attrib.get('id')
        if sid:
            sense_to_lemma[sid] = written

omw_added = 0
for syn in lex.findall('Synset'):
    pos = syn.attrib.get('partOfSpeech', 'n')
    if pos == 's':
        pos = 'a'
    member_ids = (syn.attrib.get('members') or '').split()
    seen = set()
    members = []
    for mid in member_ids:
        w = sense_to_lemma.get(mid)
        if w and w.lower() not in seen:
            seen.add(w.lower())
            members.append(w)
    def_el = syn.find('Definition')
    gloss = (def_el.text or '').strip() if def_el is not None else ''
    if not members or (len(members) < 2 and not gloss):
        continue
    sid = len(syn_list)
    syn_list.append([pos, members, gloss])
    for m in members:
        add_index(m, sid)
    omw_added += 1

pwn_notice = (
    'WordNet Release 3.0\\n'
    'This pack derives synset alignments from Wordnet Bahasa (MIT) and Princeton WordNet 3.0.\\n'
    'WordNet 3.0 Copyright 2006 by Princeton University. All rights reserved.\\n'
    'Permission to use, copy, modify and distribute this software and database and its\\n'
    'documentation for any purpose and without fee or royalty is hereby granted, provided\\n'
    'that you agree to comply with the WordNet License (https://wordnet.princeton.edu/license-and-commercial-use).\\n'
).encode('utf-8')

def write_det(zf, name, raw):
    zi = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
    zi.compress_type = zipfile.ZIP_DEFLATED
    zf.writestr(zi, raw)

payload = json.dumps({'v': 2, 's': syn_list, 'i': idx_map}, separators=(',', ':'), ensure_ascii=False).encode('utf-8')
with zipfile.ZipFile(dest, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as out:
    write_det(out, 'thesaurus.json', payload)
    write_det(out, 'LICENSE-WORDNET-BAHASA.txt', license_bytes)
    write_det(out, 'LICENSE-WORDNET.txt', pwn_notice)
print(f'id-thesaurus: {curated_count} curated + {omw_added} omw synsets, {len(idx_map)} lemmas, {len(payload)/1024/1024:.2f} MiB raw')
`;
  run('python3', ['-c', py, omwIdTar, curatedPath, dest]);
  return {
    id: 'id-thesaurus',
    version: ID_THESAURUS_VERSION,
    file,
    path: dest,
    bytes: statSync(dest).size,
    sha256: sha256Of(dest),
  };
}

function buildIdGrammarPack(outDir: string): BuiltPack {
  const rulesPath = resolve(ID_GRAMMAR_RULES_PATH);
  const file = `id-grammar_${ID_GRAMMAR_VERSION}.zip`;
  const dest = join(outDir, file);
  const py = `
import json, sys, zipfile
src, dest = sys.argv[1], sys.argv[2]
data = json.load(open(src, encoding='utf-8'))
if data.get('v') != 1:
    raise ValueError('id-grammar rules must have v == 1')
for key in ('kata_baku', 'kata_baku_phrases', 'di_locations', 'di_valid_words', 'di_verbs', 'pleonasms', 'plural_quantifiers', 'lexical_reduplications', 'dialogue_tags', 'crutch_words', 'stopwords'):
    if key not in data or not data[key]:
        raise ValueError(f'id-grammar rules missing {key}')
payload = json.dumps(data, separators=(',', ':'), ensure_ascii=False, sort_keys=True).encode('utf-8')
with zipfile.ZipFile(dest, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as out:
    zi = zipfile.ZipInfo('id_grammar.json', date_time=(2026, 1, 1, 0, 0, 0))
    zi.compress_type = zipfile.ZIP_DEFLATED
    out.writestr(zi, payload)
print(f'id-grammar: {len(data["kata_baku"])} kata_baku, {len(data["di_locations"])} di_loc, {len(data["di_verbs"])} di_verbs, {len(payload)/1024:.1f} KiB raw')
`;
  run('python3', ['-c', py, rulesPath, dest]);
  return {
    id: 'id-grammar',
    version: ID_GRAMMAR_VERSION,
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
  const omwIdTar = resolve(argValue(argv, '--omw-id') ?? join(outDir, 'cache/omw-id-2.0.tar.xz'));
  const only = argValue(argv, '--only');
  const testKey = argv.includes('--test-key');
  const keyArg = argValue(argv, '--key');

  mkdirSync(outDir, { recursive: true });
  const built: BuiltPack[] = [];
  if (!only || only === 'en-thesaurus') built.push(buildThesaurusPack(outDir, oewnZip));
  if (!only || only === 'en-grammar') built.push(buildGrammarPack(outDir));
  if (!only || only === 'id-thesaurus') built.push(buildIdThesaurusPack(outDir, omwIdTar));
  if (!only || only === 'id-grammar') built.push(buildIdGrammarPack(outDir));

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
  const sumFiles: { file: string; sha256: string }[] = [];
  for (const [id, entry] of Object.entries(manifest.packs)) {
    const file = `${id}_${entry.version}.zip`;
    const p = join(outDir, file);
    if (existsSync(p)) sumFiles.push({ file, sha256: sha256Of(p) });
  }
  const sums = sumFiles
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
