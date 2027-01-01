import { randomBytes } from 'node:crypto';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const RESERVED = new Set(['login', 'password', 'host']);
const FORBIDDEN = /^(?:host|authorization|proxy-authorization|cookie|connection|upgrade|content-length|transfer-encoding|forwarded|sec-websocket-.*|x-forwarded-.*)$/i;
const OLD_CLIENT = 'kalem/0.1.0-alpha.4 (windows)';

const [headerFile, out, flag] = process.argv.slice(2);
if (!headerFile || !out) throw new Error('usage: bun e2e/real/staging-http-probe.mjs <header file> <out-dir> [--traces-only]');
const tracesOnly = flag === '--traces-only';
const repo = join(dirname(fileURLToPath(import.meta.url)), '../..');
const STAGING = readFileSync(join(repo, 'crates/kalem-sync-shell/src/http.rs'), 'utf8')
  .match(/^pub const STAGING_BASE_URL: &str = "(https:\/\/[^"]+)";$/m)?.[1];
if (!STAGING) throw new Error('no STAGING_BASE_URL in crates/kalem-sync-shell/src/http.rs');
const sibling = join(repo, '../kalem-sync');
const { runCase, describe } = await import(pathToFileURL(join(sibling, 'contract/conformance/run.ts')).href);
const { parseCase } = await import(pathToFileURL(join(sibling, 'contract/conformance/format.ts')).href);

function stagingHeader() {
  let header = null;
  for (const line of readFileSync(headerFile, 'utf8').split(/\r?\n/)) {
    if (line.trim() === '') continue;
    const at = line.indexOf(':');
    const key = at < 0 ? '' : line.slice(0, at).trim();
    const value = at < 0 ? '' : line.slice(at + 1).trim();
    if (!key || !value) throw new Error('the header file has a line that is not `key: value`');
    if (RESERVED.has(key)) {
      if (key === 'host' && value !== STAGING) throw new Error('the header file names a host other than staging');
      continue;
    }
    if (header) throw new Error('the header file has two header lines');
    if (FORBIDDEN.test(key)) throw new Error('the header file names a refused header');
    header = [key, value];
  }
  if (!header) throw new Error('the header file has no header line');
  return header;
}

const header = stagingHeader();
const version = readFileSync(join(repo, 'Cargo.toml'), 'utf8').match(/^\[workspace\.package\][\s\S]*?^version = "([^"]+)"/m)?.[1];
if (!version) throw new Error('no workspace package version in Cargo.toml');
const current = `kalem/${version} (linux)`;

async function stagingFetch(path, init = {}) {
  const headers = new Headers(init.headers);
  headers.set(header[0], header[1]);
  return fetch(STAGING + path, { ...init, headers, redirect: 'manual' });
}

const meta = await (await stagingFetch('/v1/meta')).json();
const trial = meta.limits.trial;
const reserve = Math.max(5_000_000, Math.floor(trial.storage / 20));
let size = trial.objectMax;
let fills = Math.floor((trial.storage - reserve - size) / size) + 1;
if ((fills + 1) * size + 64 > trial.storage) {
  const targetWrites = Math.max(2, fills + 1);
  size = Math.min(trial.objectMax, Math.floor((trial.storage - Math.floor(reserve / 2)) / targetWrites));
  fills = Math.floor((trial.storage - reserve - size) / size) + 1;
}
if (size <= 0 || fills < 1 || (fills + 1) * size <= trial.storage - reserve || (fills + 1) * size + 64 > trial.storage) {
  throw new Error('the trial limits leave no room for the priority write');
}

const trace = [];
const accounts = [];
let vault = null;
const redact = (path) => (vault ? path.replaceAll(vault, '<v>') : path).replace(/\/challenge\/[^/]+/, '/challenge/<id>');
const target = {
  name: 'staging',
  async reset({ settings }) {
    if (settings !== undefined) throw new Error('the staging Target takes no settings: staging runs its own');
  },
  controls: {},
  async fetch(req) {
    const url = new URL(req.url);
    const body = req.method === 'GET' || req.method === 'HEAD' ? undefined : new Uint8Array(await req.arrayBuffer());
    const sent = new Headers(req.headers);
    const res = await stagingFetch(url.pathname + url.search, { method: req.method, headers: sent, body });
    const copy = new Uint8Array(await res.arrayBuffer());
    let json;
    try { json = JSON.parse(new TextDecoder().decode(copy)); } catch { json = undefined; }
    if (url.pathname === '/v1/auth/sign-up' && res.status === 201) {
      accounts.push({ token: json.token, authKey: JSON.parse(new TextDecoder().decode(body)).authKey });
    }
    const made = /^\/v1\/vaults\/([^/]+)$/.exec(url.pathname);
    if (made && req.method === 'PUT' && res.status === 201) vault = made[1];
    if (!url.pathname.startsWith('/v1/auth/') && !url.pathname.startsWith('/v1/challenge')) {
      trace.push({
        request: `${req.method} ${redact(url.pathname)}`,
        client: sent.get('kalem-client') ?? 'none',
        epoch: sent.has('kalem-vault-epoch') ? 'sent' : 'none',
        class: sent.get('kalem-write-class') ?? 'live',
        bytes: body?.length ?? 0,
        status: res.status,
        error: json?.error ?? null,
        resource: json?.resource ?? null,
      });
    } else {
      trace.push({ request: `${req.method} ${redact(url.pathname)}`, status: res.status });
    }
    return new Response(copy, { status: res.status, statusText: res.statusText, headers: res.headers });
  },
};

const run = randomBytes(5).toString('hex');
const put = (path, as, client, bodySpec, expect, extra = {}) => ({
  PUT: path, as, ifNoneMatch: '*', body: bodySpec, headers: { 'Kalem-Client': client, ...extra }, expect,
});
const traces = [
  { signup: 'a', login: `l54probe${run}` },
  { signin: 'b', from: 'a' },
  { vault: 'v', as: 'a' },
  { GET: '/meta', headers: { 'Kalem-Client': OLD_CLIENT }, note: 'an old app still reads the floor',
    expect: { status: 200, json: { contract: '0.17', minClient: meta.minClient } } },
  { PUT: '/vaults/${v}/o/f/older', as: 'a', ifNoneMatch: '*', body: 'KALEM-CANARY-7Q2X older',
    headers: { 'Kalem-Client': OLD_CLIENT, 'Kalem-Vault-Epoch': null }, note: 'an E4 app below the floor',
    expect: { status: 426, json: { error: 'client_too_old' } } },
  { PUT: '/vaults/${v}/o/f/unfenced', as: 'a', ifNoneMatch: '*', body: 'KALEM-CANARY-7Q2X unfenced',
    headers: { 'Kalem-Vault-Epoch': null }, note: 'no Kalem-Client and no epoch',
    expect: { status: 426, json: { error: 'update_required' } } },
  put('/vaults/${v}/o/f/current', 'a', current, 'KALEM-CANARY-7Q2X current', { status: 201 }),
  { GET: '/vaults/${v}/o/f/current', as: 'b', headers: { 'Kalem-Client': current },
    expect: { status: 200, bytes: 'KALEM-CANARY-7Q2X current' } },
];
const big = (pattern) => ({ pattern: `KALEM-CANARY-7Q2X ${pattern} `, size });
const reserveSteps = [
  put('/vaults/${v}/o/b/roomy', 'a', current, 'KALEM-CANARY-7Q2X roomy', { status: 201 }, { 'Kalem-Write-Class': 'history' }),
  ...Array.from({ length: fills }, (_, i) => put(`/vaults/\${v}/o/f/fill${i + 1}`, 'a', current, big('fill'), { status: 201 })),
  put('/vaults/${v}/o/b/archive', 'a', current, big('archive'),
    { status: 429, json: { error: 'history_reserve', resource: 'bytes' } }, { 'Kalem-Write-Class': 'history' }),
  put('/vaults/${v}/o/f/text', 'b', current, big('writer'), { status: 201 }),
  { GET: '/vaults/${v}/o/f/text', as: 'a', headers: { 'Kalem-Client': current }, expect: { status: 200, bytes: big('writer') } },
];
const c = parseCase({
  name: `objects/staging-probe-${run}`,
  about: 'the E6 version floor and History byte reserve on staging, with one disposable trial',
  steps: tracesOnly ? traces : [...traces, ...reserveSteps],
}, 'staging-http-probe');

mkdirSync(out, { recursive: true });
const started = performance.now();
let result;
let cleanup = 'no account was created';
try {
  result = await runCase(target, c);
} finally {
  for (const account of accounts) {
    const res = await stagingFetch('/v1/account/delete', {
      method: 'POST',
      headers: { authorization: `Bearer ${account.token}`, 'content-type': 'application/json', 'kalem-client': current },
      body: JSON.stringify({ authKey: account.authKey }),
    }).catch(() => null);
    cleanup = res?.status === 202 ? 'account deleted (202)' : `account delete FAILED (${res?.status ?? 'network'})`;
    trace.push({ request: 'POST /account/delete', status: res?.status ?? null });
  }
}
const seconds = ((performance.now() - started) / 1000).toFixed(1);
let text = result.outcome === 'pass' ? `${c.name}: pass` : describe(result);
for (const secret of [...(result.seen ?? []), header[1], ...accounts.flatMap((a) => [a.token, a.authKey])]) {
  if (secret) text = text.replaceAll(secret, '[redacted]');
}
const report = {
  outcome: result.outcome, seconds, client: current, minClient: meta.minClient, contract: meta.contract,
  limits: { storage: trial.storage, objectMax: size, reserve, fills }, cleanup, text, trace,
};
writeFileSync(join(out, 'probe.json'), JSON.stringify(report, null, 2));
for (const row of trace) {
  const extra = row.client ? ` [client ${row.client}, epoch ${row.epoch}, ${row.class}, ${row.bytes} B]` : '';
  console.log(`${row.request}${extra} -> ${row.status}${row.error ? ` ${row.error}` : ''}${row.resource ? ` (${row.resource})` : ''}`);
}
console.log(text);
console.log(`cleanup: ${cleanup}`);
console.log(`RESULT: ${result.outcome === 'pass' && cleanup.startsWith('account deleted') ? 'PASS' : 'FAIL'} (${seconds} s)`);
process.exitCode = result.outcome === 'pass' && cleanup.startsWith('account deleted') ? 0 : 1;
