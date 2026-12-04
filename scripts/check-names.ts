import { readFileSync } from 'node:fs';
import { join } from 'node:path';

export const MAX_BYTES = 2 * 1024 * 1024;
export const LICENCES = /^(CC0-1\.0|PDDL-1\.0|MIT|BSD(-[0-4]-Clause)?|Apache-2\.0|CC-BY-4\.0|CC-BY-SA-4\.0|ODbL-1\.0|public[- ]?domain|PD)$/i;
const ORDERS = ['given-family', 'family-given', 'single'];

const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);

export function checkNames(text: string, bytes: number): string[] {
  const out: string[] = [];
  if (bytes >= MAX_BYTES) out.push(`names.v1.json is ${bytes} bytes (limit < ${MAX_BYTES})`);
  let d: unknown;
  try {
    d = JSON.parse(text);
  } catch (e) {
    return [...out, `not JSON: ${(e as Error).message}`];
  }
  if (!isObj(d)) return [...out, 'the top level is not an object'];
  if (d.v !== 1) out.push(`v is ${JSON.stringify(d.v)}, not 1`);
  if (!Array.isArray(d.sources) || !d.sources.length) out.push('sources: a non-empty list is required');
  for (const [i, s] of (Array.isArray(d.sources) ? d.sources : []).entries()) {
    if (!isObj(s)) {
      out.push(`sources[${i}] is not an object`);
      continue;
    }
    for (const k of ['id', 'title', 'url', 'licence']) if (typeof s[k] !== 'string' || !(s[k] as string).trim()) out.push(`sources[${i}].${k} is missing`);
    if (typeof s.licence === 'string' && !LICENCES.test(s.licence)) out.push(`sources[${i}] (${String(s.id)}): licence ${s.licence} is not an allowed open licence`);
    if (!Array.isArray(s.cultures) || !s.cultures.every((c) => typeof c === 'string')) out.push(`sources[${i}].cultures must be a list of codes`);
  }
  if (!isObj(d.cultures) || !Object.keys(d.cultures).length) return [...out, 'cultures: a non-empty map is required'];
  for (const [code, c] of Object.entries(d.cultures)) {
    const at = `cultures.${code}`;
    if (!/^[a-z]{2,3}$/.test(code)) out.push(`${at}: the code should be 2–3 lower-case letters`);
    if (!isObj(c)) {
      out.push(`${at} is not an object`);
      continue;
    }
    if (typeof c.name !== 'string' || !c.name) out.push(`${at}.name is missing`);
    if (!ORDERS.includes(c.order as string)) out.push(`${at}.order ${JSON.stringify(c.order)} is not one of ${ORDERS.join(', ')}`);
    if (!Number.isInteger(c.families) || (c.families as number) < 0) out.push(`${at}.families must be an integer ≥ 0`);
    if (typeof c.macrons !== 'boolean') out.push(`${at}.macrons must be a boolean`);
    const lists = c.order === 'single' ? ['single'] : ['given', 'family'];
    if (c.order === 'single' && c.families !== 0) out.push(`${at}: a single-name culture has families 0`);
    for (const k of ['given', 'family', 'single']) {
      const list = c[k];
      if (list === undefined) {
        if (lists.includes(k)) out.push(`${at}.${k} is missing`);
        continue;
      }
      if (!Array.isArray(list) || (lists.includes(k) && !list.length)) {
        out.push(`${at}.${k} must be a non-empty list`);
        continue;
      }
      for (const [i, x] of list.entries()) {
        const where = `${at}.${k}[${i}]`;
        if (!isObj(x) || typeof x.t !== 'string' || !x.t.trim()) out.push(`${where}: t (text) is required`);
        else {
          if (x.n !== undefined && typeof x.n !== 'string') out.push(`${where}: n must be a string`);
          if (x.g !== undefined && !['m', 'f', 'u'].includes(x.g as string)) out.push(`${where}: g must be m, f or u`);
          if (x.w !== undefined && !(Number.isInteger(x.w) && (x.w as number) > 0)) out.push(`${where}: w must be a positive integer`);
        }
        if (out.length > 50) return [...out, '…'];
      }
    }
  }
  return out;
}

if (import.meta.main) {
  const file = process.argv[2] ?? join(import.meta.dir, '..', 'src-tauri', 'resources', 'names.v1.json');
  const buf = readFileSync(file);
  const problems = checkNames(buf.toString('utf8'), buf.length);
  for (const p of problems) console.log(p);
  const d = problems.length ? null : (JSON.parse(buf.toString('utf8')) as { cultures: Record<string, unknown>; sources: unknown[] });
  console.log(
    problems.length
      ? `names dataset: ${problems.length} problem(s) in ${file}`
      : `names dataset: ok, ${(buf.length / 1024).toFixed(0)} KB, ${Object.keys(d!.cultures).length} cultures, ${d!.sources.length} source(s)`,
  );
  process.exit(problems.length ? 1 : 0);
}
