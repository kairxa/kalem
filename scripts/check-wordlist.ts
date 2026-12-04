import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

export const MAX_BYTES = 256 * 1024;
const MIN_WORDS = 9_000;
const MAX_WORDS = 15_000;
export const LICENCES = /^(CC0-1\.0|PDDL-1\.0|MIT|BSD(-[23]-Clause)?|Apache-2\.0|CC-BY-4\.0|ODC-BY-1\.0|public-domain|PD)$/;
const WORD_RE = /^[a-z]{3,24}$/;
const SHA256_RE = /^[0-9a-f]{64}$/;

const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);

export function checkWordlist(wordsBuf: Buffer, metaText: string, expectedFile = 'id-common-words.v1.txt'): string[] {
  const out: string[] = [];
  if (wordsBuf.length >= MAX_BYTES) out.push(`wordlist is ${wordsBuf.length} bytes (limit < ${MAX_BYTES})`);
  const text = wordsBuf.toString('utf8');
  if (text.includes('\r')) out.push('wordlist must use LF line endings');
  if (!text.endsWith('\n')) out.push('wordlist must end with a trailing newline');
  const lines = text.endsWith('\n') ? text.slice(0, -1).split('\n') : text.split('\n');
  if (lines.length < MIN_WORDS || lines.length > MAX_WORDS) {
    out.push(`wordlist has ${lines.length} entries (expected ${MIN_WORDS}..${MAX_WORDS})`);
  }
  const seen = new Set<string>();
  for (const [i, word] of lines.entries()) {
    if (!WORD_RE.test(word)) out.push(`line ${i + 1}: ${JSON.stringify(word)} does not match ${WORD_RE}`);
    else if (word.normalize('NFC') !== word) out.push(`line ${i + 1}: ${JSON.stringify(word)} is not NFC`);
    else if (seen.has(word)) out.push(`line ${i + 1}: duplicate word ${JSON.stringify(word)}`);
    else seen.add(word);
    if (out.length > 50) return [...out, '…'];
  }

  let meta: unknown;
  try {
    meta = JSON.parse(metaText);
  } catch (e) {
    return [...out, `meta is not JSON: ${(e as Error).message}`];
  }
  if (!isObj(meta)) return [...out, 'meta top level is not an object'];
  if (meta.v !== 1) out.push(`meta.v is ${JSON.stringify(meta.v)}, not 1`);
  if (meta.language !== 'id') out.push(`meta.language is ${JSON.stringify(meta.language)}, not "id"`);
  if (meta.file !== expectedFile) out.push(`meta.file is ${JSON.stringify(meta.file)}, not ${JSON.stringify(expectedFile)}`);
  if (meta.count !== lines.length) out.push(`meta.count (${String(meta.count)}) does not match actual count (${lines.length})`);
  if (meta.bytes !== wordsBuf.length) out.push(`meta.bytes (${String(meta.bytes)}) does not match actual bytes (${wordsBuf.length})`);
  const actualSha = createHash('sha256').update(wordsBuf).digest('hex');
  if (typeof meta.sha256 !== 'string' || !SHA256_RE.test(meta.sha256)) out.push('meta.sha256 must be 64 lowercase hex chars');
  else if (meta.sha256 !== actualSha) out.push(`meta.sha256 (${meta.sha256}) does not match actual sha256 (${actualSha})`);
  if (!Array.isArray(meta.sources) || !meta.sources.length) out.push('meta.sources: a non-empty list is required');
  for (const [i, s] of (Array.isArray(meta.sources) ? meta.sources : []).entries()) {
    if (!isObj(s)) {
      out.push(`meta.sources[${i}] is not an object`);
      continue;
    }
    for (const k of ['id', 'title', 'url', 'licence', 'licenceUrl', 'attribution', 'fetched']) {
      if (typeof s[k] !== 'string' || !(s[k] as string).trim()) out.push(`meta.sources[${i}].${k} is missing`);
    }
    if (typeof s.licenceUrl === 'string' && s.licenceUrl.trim() && !s.licenceUrl.startsWith('https://')) {
      out.push(`meta.sources[${i}].licenceUrl must start with https://`);
    }
    if (typeof s.licence === 'string' && !LICENCES.test(s.licence)) {
      out.push(`meta.sources[${i}] (${String(s.id)}): licence ${s.licence} is not an allowed open licence`);
    }
    if (typeof s.rawSha256 !== 'string' || !SHA256_RE.test(s.rawSha256)) {
      out.push(`meta.sources[${i}].rawSha256 must be 64 lowercase hex chars`);
    }
  }
  return out;
}

if (import.meta.main) {
  const dir = join(import.meta.dir, '..', 'crates', 'kalem-sync-crypto', 'data');
  const wordsPath = process.argv[2] ?? join(dir, 'id-common-words.v1.txt');
  const metaPath = process.argv[3] ?? join(dir, 'id-common-words.v1.meta.json');
  const wordsBuf = readFileSync(wordsPath);
  const metaText = readFileSync(metaPath, 'utf8');
  const problems = checkWordlist(wordsBuf, metaText);
  for (const p of problems) console.log(p);
  const meta = problems.length ? null : (JSON.parse(metaText) as { count: number; sources: unknown[] });
  console.log(
    problems.length
      ? `indonesian wordlist: ${problems.length} problem(s) in ${wordsPath}`
      : `indonesian wordlist: ok, ${(wordsBuf.length / 1024).toFixed(0)} KB, ${meta!.count} words, ${meta!.sources.length} source(s)`,
  );
  process.exit(problems.length ? 1 : 0);
}
