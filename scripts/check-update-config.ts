import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

import { channelFor, endpointFor } from './release';

const AI_HOOK = 'nsis/ai-hooks.nsh';
const STUB_CONFIG = 'crates/kalem-installer/src/config.rs';
const STUB_PUBKEY_CHECK = 'stub installer embeds the shipped pubkey';
const UPDATE_SMOKE_SYNC_CHECK = 'update-smoke.mjs matches FIRST_CHECK_MS';
const REAL_SH_STDIN_CHECK = 'e2e/real/*.sh closes stdin on Windows interop';
const UPDATE_STORE = 'src/lib/update/update.svelte.ts';
const UPDATE_SMOKE_MJS = 'e2e/real/update-smoke.mjs';
const REAL_DIR = 'e2e/real';
const TEST_KEYS = ['src-tauri/tests/fixtures/update/test.key', 'src-tauri/tests/fixtures/update/foreign.key'];
const SECRET_COMMENT = ['untrusted comment:', 'rsign', 'encrypted', 'secret', 'key'].join(' ');
const SECRET_MARKERS = [SECRET_COMMENT, Buffer.from(SECRET_COMMENT).toString('base64').slice(0, 56)];
const SEMVER = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;

interface Row { check: string; ok: boolean; detail: string }

const decode = (b64: string) => {
  try {
    return Buffer.from(b64, 'base64').toString('utf8');
  } catch {
    return '';
  }
};

function runChecks(root: string, tracked: string[]): Row[] {
  const rows: Row[] = [];
  const push = (check: string, ok: boolean, detail: string) => rows.push({ check, ok, detail });
  const read = (rel: string) => readFileSync(join(root, rel), 'utf8');
  const json = (rel: string) => JSON.parse(read(rel));

  const conf = json('src-tauri/tauri.conf.json');
  const up = conf.plugins?.updater ?? {};
  const expectedChannel = typeof conf.version === 'string' && SEMVER.test(conf.version) ? channelFor(conf.version) : null;
  const expectedPlain = expectedChannel ? endpointFor(expectedChannel, 'plain') : null;
  const expectedAi = expectedChannel ? endpointFor(expectedChannel, 'ai') : null;
  const pub = decode(up.pubkey ?? '');
  const testPubs = TEST_KEYS.map((k) => (existsSync(join(root, `${k}.pub`)) ? read(`${k}.pub`).trim() : '')).filter(Boolean);
  const problems: string[] = [];
  if (!/^untrusted comment: minisign public key: [0-9A-F]{16}\n[A-Za-z0-9+/=]{56}\n?$/.test(pub)) problems.push('pubkey is not a minisign public key');
  if (testPubs.includes((up.pubkey ?? '').trim())) problems.push('pubkey is a test key');
  if (!expectedPlain || JSON.stringify(up.endpoints) !== JSON.stringify([expectedPlain])) problems.push(`endpoints ${JSON.stringify(up.endpoints)}`);
  if (up.requireSignedVersion !== true) problems.push('requireSignedVersion is not true');
  if ('allowDowngrades' in up) problems.push('allowDowngrades is set');
  for (const k of Object.keys(up)) if (/^dangerous/.test(k)) problems.push(`${k} is set`);
  if (up.windows?.installerArgs !== undefined) problems.push('windows.installerArgs is set');
  if (up.windows?.installMode !== 'passive') problems.push(`windows.installMode ${JSON.stringify(up.windows?.installMode)}`);
  if (conf.bundle?.createUpdaterArtifacts) problems.push('bundle.createUpdaterArtifacts is on');
  push('tauri.conf.json updater', problems.length === 0, problems.length ? problems.join('; ') : `pubkey ${pub.split('\n')[0].slice(-16)}, ${expectedPlain}, signed version required, passive`);

  const ai = json('src-tauri/tauri.ai.conf.json');
  const aiProblems: string[] = [];
  if (!expectedAi || JSON.stringify(ai.plugins?.updater?.endpoints) !== JSON.stringify([expectedAi])) aiProblems.push(`endpoints ${JSON.stringify(ai.plugins?.updater?.endpoints)}`);
  if (ai.bundle?.windows?.nsis?.installerHooks !== AI_HOOK) aiProblems.push(`installerHooks ${JSON.stringify(ai.bundle?.windows?.nsis?.installerHooks)}`);
  else if (!existsSync(join(root, 'src-tauri', AI_HOOK))) aiProblems.push(`${AI_HOOK} is missing`);
  const aiOther = Object.keys(ai.plugins?.updater ?? {}).filter((k) => k !== 'endpoints');
  if (aiOther.length) aiProblems.push(`it overrides ${aiOther.join(', ')} (only endpoints may differ)`);
  push('tauri.ai.conf.json updater', aiProblems.length === 0, aiProblems.length ? aiProblems.join('; ') : `${expectedAi}, ${AI_HOOK}`);

  const stubProblems: string[] = [];
  if (!existsSync(join(root, STUB_CONFIG))) {
    stubProblems.push(`${STUB_CONFIG} is missing`);
  } else {
    const stubSrc = read(STUB_CONFIG);
    const stubPub = /pub\s+const\s+RELEASE_PUBKEY\s*:\s*&str\s*=\s*"([^"]+)"\s*;/.exec(stubSrc)?.[1]?.trim();
    const expectedPub = (up.pubkey ?? '').trim();
    if (!stubPub) stubProblems.push(`RELEASE_PUBKEY not found in ${STUB_CONFIG}`);
    else if (testPubs.includes(stubPub)) stubProblems.push('RELEASE_PUBKEY is a test key');
    else if (stubPub !== expectedPub) stubProblems.push(`RELEASE_PUBKEY differs from src-tauri/tauri.conf.json`);
  }
  push(STUB_PUBKEY_CHECK, stubProblems.length === 0, stubProblems.length ? stubProblems.join('; ') : STUB_CONFIG);

  const shipped = ['src-tauri/tauri.conf.json', 'src-tauri/tauri.ai.conf.json'];
  const leaks = shipped.filter((f) => {
    const c = json(f);
    return /remote-debugging|127\.0\.0\.1|localhost/.test(JSON.stringify([c.plugins ?? {}, c.app?.windows ?? []]));
  });
  push('shipped configs hold no test endpoint or CDP flag', leaks.length === 0, leaks.length ? leaks.join(', ') : shipped.join(', '));
  const capDir = join(root, 'src-tauri/capabilities');
  const caps = existsSync(capDir) ? readdirSync(capDir).filter((f) => f.endsWith('.json')) : [];
  const granting = caps.filter((f) => /"updater:/.test(readFileSync(join(capDir, f), 'utf8')));
  push('no capability grants updater:*', granting.length === 0, granting.length ? granting.join(', ') : `${caps.length} capability files`);
  const csp = createHash('sha256').update(JSON.stringify(conf.app?.security?.csp ?? null)).digest('hex');
  push('the CSP matches the pinned policy', csp === CSP_SHA256, csp === CSP_SHA256 ? 'sha256 matches' : `sha256 ${csp.slice(0, 12)}…, expected ${CSP_SHA256.slice(0, 12)}…`);
  push('freezePrototype is enabled', conf.app?.security?.freezePrototype === true, `freezePrototype=${String(conf.app?.security?.freezePrototype)}`);
  const securityOverlays = readdirSync(join(root, 'src-tauri'))
    .filter((f) => /^tauri\..+\.conf\.json$/.test(f))
    .filter((f) => json(`src-tauri/${f}`).app?.security !== undefined);
  push('no config overlay overrides app.security', securityOverlays.length === 0, securityOverlays.length ? securityOverlays.join(', ') : 'none');
  const commands = readFileSync(join(root, 'src/lib/ipc/types/commands.ts'), 'utf8');
  const aiCommands = existsSync(join(root, 'src/lib/ipc/types/ai-commands.ts')) ? readFileSync(join(root, 'src/lib/ipc/types/ai-commands.ts'), 'utf8') : '';
  const missing = UPDATE_COMMANDS.filter((c) => !commands.includes(`"${c}"`));
  const inAi = UPDATE_COMMANDS.filter((c) => aiCommands.includes(`"${c}"`));
  push('update commands are in COMMANDS, not AI_COMMANDS', missing.length + inAi.length === 0, [missing.length ? `missing: ${missing.join(', ')}` : '', inAi.length ? `in AI_COMMANDS: ${inAi.join(', ')}` : ''].filter(Boolean).join('; ') || `${UPDATE_COMMANDS.length} commands`);

  const overlays = readdirSync(join(root, 'src-tauri')).filter((f) => /^tauri\.update-test.*\.conf\.json$/.test(f));
  const overlayProblems: string[] = [];
  for (const f of overlays) {
    const o = json(`src-tauri/${f}`);
    if (o.identifier !== undefined && o.identifier === conf.identifier) overlayProblems.push(`${f}: the shipped identifier`);
  }
  if (overlays.includes('tauri.update-test.conf.json')) {
    const base = json('src-tauri/tauri.update-test.conf.json');
    if (typeof base.identifier !== 'string' || base.identifier === conf.identifier) overlayProblems.push('tauri.update-test.conf.json: no identifier of its own');
    const shippedMain = (conf.app?.windows ?? []).find((w: { label?: string }) => w.label === 'main');
    const testMain = (base.app?.windows ?? []).find((w: { label?: string }) => w.label === 'main');
    const { additionalBrowserArgs: _cdp, ...rest } = testMain ?? {};
    if (!testMain) overlayProblems.push('tauri.update-test.conf.json: no main window (the relaunch would have no CDP)');
    else if (JSON.stringify(rest) !== JSON.stringify(shippedMain)) overlayProblems.push('tauri.update-test.conf.json: its main window differs from the shipped one beyond additionalBrowserArgs');
  }
  push('test overlays keep their own identifier', overlayProblems.length === 0, overlayProblems.length ? overlayProblems.join('; ') : `${overlays.length} overlay(s)`);

  const workspaceToml = read('Cargo.toml');
  const workspaceVersion = /^\[workspace\.package\][\s\S]*?^version = "([^"]+)"/m.exec(workspaceToml)?.[1];
  const srcTauriInherits = /^\[package\][\s\S]*?^version\.workspace\s*=\s*true\b/m.test(read('src-tauri/Cargo.toml'));
  const lockText = read('Cargo.lock');
  const versions: Record<string, string | undefined> = {
    'package.json': json('package.json').version,
    'tauri.conf.json': conf.version,
    'Cargo.toml': workspaceVersion,
    'src-tauri/Cargo.toml': srcTauriInherits ? workspaceVersion : /^\[package\][\s\S]*?^version = "([^"]+)"/m.exec(read('src-tauri/Cargo.toml'))?.[1],
    'Cargo.lock': /\[\[package\]\]\nname = "kalem"\nversion = "([^"]+)"/.exec(lockText)?.[1],
  };
  const membersBlock = /^\[workspace\][\s\S]*?^members\s*=\s*\[([\s\S]*?)\]/m.exec(workspaceToml)?.[1] ?? '';
  for (const [, dir] of membersBlock.matchAll(/"([^"]+)"/g)) {
    const manifestPath = join(root, dir!, 'Cargo.toml');
    if (!existsSync(manifestPath)) continue;
    const manifest = readFileSync(manifestPath, 'utf8');
    if (!/^\[package\][\s\S]*?^version\.workspace\s*=\s*true\b/m.test(manifest)) continue;
    const pkgName = /^\[package\][\s\S]*?^name\s*=\s*"([^"]+)"/m.exec(manifest)?.[1];
    if (!pkgName || pkgName === 'kalem') continue;
    const escaped = pkgName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    versions[`Cargo.lock (${pkgName})`] = new RegExp(`\\[\\[package\\]\\]\\nname = "${escaped}"\\nversion = "([^"]+)"`).exec(lockText)?.[1];
  }
  const vals = [...new Set(Object.values(versions))];
  const oneVersion = vals.length === 1 && typeof vals[0] === 'string' && SEMVER.test(vals[0]);
  push('one version everywhere', oneVersion, Object.entries(versions).map(([k, v]) => `${k} ${v}`).join(', ') + (oneVersion ? '' : ' (bump with bun scripts/bump-version.ts <version>)'));

  const holders = tracked.filter((f) => {
    if (TEST_KEYS.includes(f)) return false;
    let text: string;
    try {
      text = readFileSync(join(root, f), 'latin1');
    } catch {
      return false;
    }
    return SECRET_MARKERS.some((m) => text.includes(m));
  });
  push('no tracked secret key (but the two test keys)', holders.length === 0, holders.length ? holders.join(', ') : `${tracked.length} files`);
  rows.push(updateSmokeSync(root));
  rows.push(realShStdinGuard(root));
  return rows;
}

const WIN_EXE_RE = /(?:node|powershell|pwsh|cmd|7z)\.exe/i;
const WIN_EXE_HEAD_RE = /(?:^|[/\\])(?:node|powershell|pwsh|cmd|7z)\.exe$/i;

function parseNum(raw: string): number | null {
  const n = Number(raw.replace(/_/g, ''));
  return Number.isFinite(n) ? n : null;
}

function parseFirstCheckMs(source: string): number | null {
  const raw = /\bconst\s+FIRST_CHECK_MS\s*=\s*([0-9][0-9_]*)\s*;/.exec(source)?.[1];
  if (!raw) return null;
  const n = parseNum(raw);
  return n !== null && n > 0 ? n : null;
}

function parseBeforeCheckMs(source: string, firstCheckMs: number): number | null {
  const expr = /\bconst\s+BEFORE_FIRST_CHECK_MS\s*=\s*([^;\n]+);/.exec(source)?.[1]?.trim();
  if (!expr) return null;
  const div = /^Math\.floor\(\s*FIRST_CHECK_MS\s*\/\s*([0-9][0-9_]*)\s*\)$/.exec(expr);
  if (div) {
    const d = parseNum(div[1]);
    return d !== null && d > 1 ? Math.floor(firstCheckMs / d) : null;
  }
  if (/^[0-9][0-9_]*$/.test(expr)) return parseNum(expr);
  if (expr === 'FIRST_CHECK_MS') return firstCheckMs;
  return null;
}

function updateSmokeSync(root: string): Row {
  const storePath = join(root, UPDATE_STORE);
  const smokePath = join(root, UPDATE_SMOKE_MJS);
  if (!existsSync(storePath) || !existsSync(smokePath)) {
    return { check: UPDATE_SMOKE_SYNC_CHECK, ok: false, detail: `missing ${!existsSync(storePath) ? UPDATE_STORE : UPDATE_SMOKE_MJS}` };
  }
  const appMs = parseFirstCheckMs(readFileSync(storePath, 'utf8'));
  const smokeSrc = readFileSync(smokePath, 'utf8');
  const smokeMs = parseFirstCheckMs(smokeSrc);
  const problems: string[] = [];
  if (appMs === null) problems.push(`FIRST_CHECK_MS not found in ${UPDATE_STORE}`);
  if (smokeMs === null) problems.push(`FIRST_CHECK_MS not found in ${UPDATE_SMOKE_MJS}`);
  if (appMs !== null && smokeMs !== null && smokeMs !== appMs) {
    problems.push(`${UPDATE_SMOKE_MJS} has ${smokeMs} ms, ${UPDATE_STORE} has ${appMs} ms`);
  }
  if (appMs !== null) {
    const beforeMs = parseBeforeCheckMs(smokeSrc, appMs);
    if (beforeMs === null || beforeMs <= 0 || beforeMs >= appMs) {
      problems.push(`BEFORE_FIRST_CHECK_MS must be in (0, ${appMs}) ms (got ${beforeMs ?? 'unparsed'})`);
    }
    const waitMatch = /([A-Za-z0-9_]+)\s*-\s*\(Date\.now\(\)\s*-\s*launchedAt\)/.exec(smokeSrc);
    if (!waitMatch) {
      problems.push('missing pre-check wait relative to launchedAt');
    } else if (/^[0-9][0-9_]*$/.test(waitMatch[1])) {
      const waitMs = parseNum(waitMatch[1]);
      if (waitMs === null || waitMs >= appMs) problems.push(`pre-check wait ${waitMatch[1]} ms >= FIRST_CHECK_MS (${appMs} ms)`);
    } else if (waitMatch[1] !== 'BEFORE_FIRST_CHECK_MS') {
      problems.push(`unexpected pre-check wait symbol ${waitMatch[1]}`);
    }
    const pollMatch = /poll\([^\n]*?timeout:\s*([^\n]+?),\s*what:\s*'the automatic check'/.exec(smokeSrc);
    if (!pollMatch) {
      problems.push("missing automatic-check poll timeout");
    } else {
      const tExpr = pollMatch[1].trim();
      const lit = /^[0-9][0-9_]*$/.test(tExpr) ? parseNum(tExpr) : null;
      if (lit !== null && lit < appMs) problems.push(`automatic-check poll timeout ${lit} ms < FIRST_CHECK_MS (${appMs} ms)`);
      else if (lit === null && !/\bFIRST_CHECK_MS\b/.test(tExpr)) problems.push(`automatic-check poll timeout must reference FIRST_CHECK_MS (got ${tExpr})`);
    }
  }
  return {
    check: UPDATE_SMOKE_SYNC_CHECK,
    ok: problems.length === 0,
    detail: problems.length ? problems.join('; ') : `FIRST_CHECK_MS=${appMs} ms`,
  };
}

function stripShellHeredocs(rawLines: string[]): string[] {
  const out: string[] = [];
  let endTag: string | null = null;
  let stripTabs = false;
  for (const line of rawLines) {
    if (endTag !== null) {
      const cmp = stripTabs ? line.replace(/^\t+/, '') : line;
      if (cmp === endTag) endTag = null;
      out.push('');
      continue;
    }
    out.push(line);
    const m = /<<(-?)\s*(?:'([^']+)'|"([^"]+)"|([A-Za-z_][A-Za-z0-9_]*))/.exec(line);
    if (m && !/<<</.test(line.slice(Math.max(0, m.index - 1), m.index + 3))) {
      stripTabs = m[1] === '-';
      endTag = m[2] ?? m[3] ?? m[4] ?? null;
    }
  }
  return out;
}

function joinShellLines(source: string): Array<{ lineNo: number; text: string }> {
  const raw = stripShellHeredocs(source.split(/\r?\n/));
  const out: Array<{ lineNo: number; text: string }> = [];
  let buf = '';
  let start = 1;
  for (let i = 0; i < raw.length; i++) {
    const line = raw[i];
    if (!buf) start = i + 1;
    if (line.endsWith('\\') && !line.endsWith('\\\\')) {
      buf += `${line.slice(0, -1)} `;
    } else {
      out.push({ lineNo: start, text: buf + line });
      buf = '';
    }
  }
  if (buf) out.push({ lineNo: start, text: buf });
  return out;
}

function findBalancedParenEnd(text: string, openIdx: number): number {
  let depth = 0;
  let quote: "'" | '"' | null = null;
  for (let i = openIdx; i < text.length; i++) {
    const ch = text[i];
    if (quote === null && ch === '\\' && i + 1 < text.length) {
      i++;
      continue;
    }
    if (quote === null && (ch === "'" || ch === '"')) {
      quote = ch;
      continue;
    }
    if (quote !== null) {
      if (quote === '"' && ch === '\\' && i + 1 < text.length) {
        i++;
        continue;
      }
      if (ch === quote) quote = null;
      continue;
    }
    if (ch === '(') depth++;
    else if (ch === ')') {
      depth--;
      if (depth === 0) return i;
    }
  }
  return -1;
}

function extractCommandSubs(text: string): { masked: string; subs: string[] } {
  const subs: string[] = [];
  let masked = '';
  let quote: "'" | '"' | null = null;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quote === null && ch === '\\' && i + 1 < text.length) {
      masked += text.slice(i, i + 2);
      i++;
      continue;
    }
    if (quote === null && (ch === "'" || ch === '"')) {
      quote = ch;
      masked += ch;
      continue;
    }
    if (quote === "'") {
      if (ch === "'") quote = null;
      masked += ch;
      continue;
    }
    if (quote === '"' && ch === '\\' && i + 1 < text.length) {
      masked += text.slice(i, i + 2);
      i++;
      continue;
    }
    if (ch === '$' && text[i + 1] === '(') {
      const end = findBalancedParenEnd(text, i + 1);
      if (end > i + 1) {
        subs.push(text.slice(i + 2, end));
        masked += '""';
        i = end;
        continue;
      }
    }
    if (quote === '"' && ch === '"') quote = null;
    masked += ch;
  }
  return { masked, subs };
}

function splitShellSegments(line: string): string[] {
  const rawSegs: string[] = [];
  let cur = '';
  let quote: "'" | '"' | null = null;
  let subDepth = 0;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (quote === null && ch === '\\' && i + 1 < line.length) {
      cur += line.slice(i, i + 2);
      i++;
      continue;
    }
    if (quote === null && subDepth === 0 && ch === '#') {
      const prev = i === 0 ? ' ' : line[i - 1];
      if (/[\s;&|({]/.test(prev)) break;
    }
    if (quote === null && (ch === "'" || ch === '"')) {
      quote = ch;
      cur += ch;
      continue;
    }
    if (quote !== null) {
      if (quote === '"' && ch === '\\' && i + 1 < line.length) {
        cur += line.slice(i, i + 2);
        i++;
        continue;
      }
      if (quote === '"' && ch === '$' && line[i + 1] === '(') {
        const end = findBalancedParenEnd(line, i + 1);
        if (end > i + 1) {
          cur += line.slice(i, end + 1);
          i = end;
          continue;
        }
      }
      if (ch === quote) quote = null;
      cur += ch;
      continue;
    }
    if (ch === '$' && line[i + 1] === '(') {
      const end = findBalancedParenEnd(line, i + 1);
      if (end > i + 1) {
        cur += line.slice(i, end + 1);
        i = end;
        continue;
      }
    }
    if (ch === '(') subDepth++;
    else if (ch === ')' && subDepth > 0) subDepth--;
    if (subDepth === 0) {
      const two = line.slice(i, i + 2);
      if (two === '&&' || two === '||') {
        rawSegs.push(cur);
        cur = '';
        i++;
        continue;
      }
      if (ch === ';' || ch === '|') {
        rawSegs.push(cur);
        cur = '';
        continue;
      }
    }
    cur += ch;
  }
  rawSegs.push(cur);
  const out: string[] = [];
  for (const seg of rawSegs) {
    const trimmed = seg.trim();
    if (!trimmed) continue;
    const { masked, subs } = extractCommandSubs(trimmed);
    if (trimmed.startsWith('(')) {
      const close = findBalancedParenEnd(trimmed, 0);
      if (close > 0) {
        const trailer = trimmed.slice(close + 1);
        if (!hasStdinRedirect(trailer)) out.push(...splitShellSegments(trimmed.slice(1, close)));
        for (const sub of subs) out.push(...splitShellSegments(sub));
        continue;
      }
    }
    out.push(masked);
    for (const sub of subs) out.push(...splitShellSegments(sub));
  }
  return out;
}

function stripQuotedForRedirectCheck(segment: string): string {
  let out = '';
  let quote: "'" | '"' | null = null;
  for (let i = 0; i < segment.length; i++) {
    const ch = segment[i];
    if (quote === null && ch === '\\' && i + 1 < segment.length) {
      i++;
      continue;
    }
    if (quote === null && (ch === "'" || ch === '"')) {
      quote = ch;
      out += ' ';
      continue;
    }
    if (quote !== null) {
      if (quote === '"' && ch === '\\' && i + 1 < segment.length) i++;
      else if (ch === quote) quote = null;
      continue;
    }
    out += ch;
  }
  return out;
}

function hasStdinRedirect(maskedSegment: string): boolean {
  const unquoted = stripQuotedForRedirectCheck(maskedSegment);
  return /(?:^|[^\d<>])0?<\s*\/dev\/null(?=$|[\s)&;|<>])/.test(unquoted) || /(?:^|\s)0?<<</.test(unquoted) || /(?:^|\s)0?<<-?/.test(unquoted);
}

function commandHead(segment: string): string | null {
  let s = segment.trim().replace(/^[(]+/, '').trim();
  const assignRe = /^(?:(?:export|local|readonly|declare(?:\s+-[a-zA-Z]+)*)\s+)*[A-Za-z_][A-Za-z0-9_]*=(?:"(?:\\.|[^"])*"|'[^']*'|[^\s]*)(?:\s+|$)/;
  const kwRe = /^(?:if|elif|then|else|do|while|until|!|time|\{|exec|env(?:\s+(?:-[a-zA-Z]+|-u\s+\S+))*|command)\s+/;
  for (;;) {
    if (/^command\s+-[vV]\b/.test(s)) return null;
    if (kwRe.test(s)) {
      s = s.replace(kwRe, '').trimStart();
      continue;
    }
    if (assignRe.test(s)) {
      const next = s.replace(assignRe, '').trimStart();
      if (!next) return null;
      s = next;
      continue;
    }
    break;
  }
  const m = /^("(?:\\.|[^"])*"|'[^']*'|[^\s()]+)/.exec(s);
  if (!m) return null;
  return m[1].replace(/^["']|["']$/g, '');
}

function isWinInteropHead(head: string, winVars: Set<string>): boolean {
  if (WIN_EXE_HEAD_RE.test(head)) return true;
  const v = /^\$(?:\{([A-Za-z_][A-Za-z0-9_]*)\}|([A-Za-z_][A-Za-z0-9_]*))$/.exec(head);
  const name = v?.[1] ?? v?.[2];
  return name ? winVars.has(name) : false;
}

function realShStdinGuard(root: string): Row {
  const dir = join(root, REAL_DIR);
  if (!existsSync(dir)) return { check: REAL_SH_STDIN_CHECK, ok: false, detail: `missing ${REAL_DIR}` };
  const scripts = readdirSync(dir).filter((f) => f.endsWith('.sh')).sort();
  const problems: string[] = [];
  for (const name of scripts) {
    const lines = joinShellLines(readFileSync(join(dir, name), 'utf8'));
    const winVars = new Set<string>();
    for (const { text } of lines) {
      const m = /^\s*(?:(?:export|local|readonly|declare(?:\s+-[a-zA-Z]+)*)\s+)*([A-Za-z_][A-Za-z0-9_]*)=(.*)$/.exec(text);
      if (m && WIN_EXE_RE.test(m[2])) winVars.add(m[1]);
    }
    for (const { lineNo, text } of lines) {
      if (/^\s*#/.test(text)) continue;
      for (const seg of splitShellSegments(text)) {
        const head = commandHead(seg);
        if (!head || !isWinInteropHead(head, winVars)) continue;
        if (!hasStdinRedirect(seg)) {
          problems.push(`${REAL_DIR}/${name}:${lineNo} (${head} missing < /dev/null)`);
        }
      }
    }
  }
  return {
    check: REAL_SH_STDIN_CHECK,
    ok: problems.length === 0,
    detail: problems.length ? problems.join('; ') : `${scripts.length} script(s)`,
  };
}

const STAGING_HOST = ['sync-staging', 'kalem.ink'].join('.');
const PUBLISH_STAGING_HOST = ['publish-api-staging', 'kalem.ink'].join('.');
const STUDIO_STAGING_HOST = ['studio-staging', 'kalem.ink'].join('.');
const STAGING_SOURCE = {
  URL: `https://${STAGING_HOST}`,
  host: STAGING_HOST,
  publishHost: PUBLISH_STAGING_HOST,
  studioHost: STUDIO_STAGING_HOST,
  cfg: ['kalem', 'staging'].join('_'),
  env: ['KALEM', 'SYNC', 'STAGING'].join('_'),
};
const SHIPPED_SOURCE = ['src', 'public', 'src-tauri/src', 'src-tauri/resources', 'src-tauri/nsis',
  'src-tauri/capabilities', 'src-tauri/icons', '.cargo', 'src-tauri/.cargo', 'crates'];
const STAGING_CHECK = 'staging values stay in their source files';

const STAGING_BUILD_RS_CHECK = 'staging crates declare build.rs cfg';

type RustToken = { kind: 'ident' | 'str' | 'punct' | 'other'; text: string };

function tokenizeRust(code: string): RustToken[] {
  const tokens: RustToken[] = [];
  const n = code.length;
  let i = 0;
  while (i < n) {
    const ch = code[i];
    if (ch <= ' ') {
      i++;
      continue;
    }
    if (ch === '/' && code[i + 1] === '/') {
      i += 2;
      while (i < n && code[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && code[i + 1] === '*') {
      i += 2;
      let depth = 1;
      while (i < n && depth > 0) {
        if (code[i] === '/' && code[i + 1] === '*') {
          depth++;
          i += 2;
        } else if (code[i] === '*' && code[i + 1] === '/') {
          depth--;
          i += 2;
        } else {
          i++;
        }
      }
      continue;
    }
    if (ch === 'r' || ((ch === 'b' || ch === 'c') && code[i + 1] === 'r')) {
      let j = ch === 'r' ? i + 1 : i + 2;
      let hashes = 0;
      while (j < n && code[j] === '#') {
        hashes++;
        j++;
      }
      if (j < n && code[j] === '"') {
        j++;
        while (j < n) {
          if (code[j] === '"') {
            let k = 0;
            while (k < hashes && j + 1 + k < n && code[j + 1 + k] === '#') k++;
            if (k === hashes) {
              j += 1 + hashes;
              break;
            }
          }
          j++;
        }
        tokens.push({ kind: 'other', text: 'raw_str' });
        i = j;
        continue;
      }
    }
    if ((ch === 'b' || ch === 'c') && code[i + 1] === '"') {
      i += 2;
      while (i < n) {
        if (code[i] === '\\') i += 2;
        else if (code[i] === '"') {
          i++;
          break;
        } else i++;
      }
      tokens.push({ kind: 'other', text: 'bstr' });
      continue;
    }
    if (ch === 'b' && code[i + 1] === "'") {
      i += 2;
      while (i < n) {
        if (code[i] === '\\') i += 2;
        else if (code[i] === "'") {
          i++;
          break;
        } else i++;
      }
      tokens.push({ kind: 'other', text: 'bchar' });
      continue;
    }
    if (ch === '"') {
      i++;
      const start = i;
      while (i < n) {
        if (code[i] === '\\') i += 2;
        else if (code[i] === '"') break;
        else i++;
      }
      tokens.push({ kind: 'str', text: code.slice(start, i) });
      if (i < n) i++;
      continue;
    }
    if (ch === "'") {
      if (i + 1 < n && code[i + 1] === '\\') {
        i = Math.min(n, i + 3);
        while (i < n && code[i] !== "'") i++;
        if (i < n) i++;
        tokens.push({ kind: 'other', text: 'char' });
        continue;
      }
      const cp = code.codePointAt(i + 1);
      const step = cp !== undefined && cp > 0xffff ? 2 : 1;
      if (i + 1 + step < n && code[i + 1 + step] === "'") {
        i += 2 + step;
        tokens.push({ kind: 'other', text: 'char' });
        continue;
      }
      i++;
      while (i < n && /[A-Za-z0-9_]/.test(code[i])) i++;
      tokens.push({ kind: 'other', text: 'lifetime' });
      continue;
    }
    if (ch === 'r' && code[i + 1] === '#' && /[A-Za-z_]/.test(code[i + 2] ?? '')) {
      const start = i;
      i += 2;
      while (i < n && /[A-Za-z0-9_]/.test(code[i])) i++;
      tokens.push({ kind: 'ident', text: code.slice(start, i) });
      continue;
    }
    if (/[A-Za-z_]/.test(ch)) {
      const start = i;
      while (i < n && /[A-Za-z0-9_]/.test(code[i])) i++;
      tokens.push({ kind: 'ident', text: code.slice(start, i) });
      continue;
    }
    if (/[0-9]/.test(ch)) {
      const start = i;
      while (i < n && /[A-Za-z0-9_]/.test(code[i])) i++;
      tokens.push({ kind: 'other', text: code.slice(start, i) });
      continue;
    }
    tokens.push({ kind: 'punct', text: ch });
    i++;
  }
  return tokens;
}

function skipBalancedTokens(tokens: RustToken[], openIdx: number, open: string, close: string): number {
  let depth = 0;
  for (let i = openIdx; i < tokens.length; i++) {
    if (tokens[i].kind === 'punct') {
      if (tokens[i].text === open) depth++;
      else if (tokens[i].text === close) {
        depth--;
        if (depth === 0) return i;
      }
    }
  }
  return tokens.length;
}

function rustIdentName(tok: RustToken): string {
  return tok.text.startsWith('r#') ? tok.text.slice(2) : tok.text;
}

function findFnBodyStart(tokens: RustToken[], startIdx: number): number {
  let j = startIdx;
  let parenDepth = 0;
  let bracketDepth = 0;
  let angleDepth = 0;
  while (j < tokens.length) {
    const t = tokens[j];
    if (t.kind === 'punct') {
      if (t.text === '(') parenDepth++;
      else if (t.text === ')') parenDepth = Math.max(0, parenDepth - 1);
      else if (t.text === '[') bracketDepth++;
      else if (t.text === ']') bracketDepth = Math.max(0, bracketDepth - 1);
      else if (t.text === '<' && parenDepth === 0 && bracketDepth === 0) angleDepth++;
      else if (
        t.text === '>' &&
        parenDepth === 0 &&
        bracketDepth === 0 &&
        angleDepth > 0 &&
        !(tokens[j - 1]?.kind === 'punct' && tokens[j - 1].text === '-')
      ) {
        angleDepth--;
      } else if (t.text === '{') {
        const afterMacroBang = tokens[j - 1]?.kind === 'punct' && tokens[j - 1].text === '!';
        if (!afterMacroBang && parenDepth === 0 && bracketDepth === 0 && angleDepth === 0) return j;
        j = skipBalancedTokens(tokens, j, '{', '}');
      } else if (t.text === ';' && parenDepth === 0 && bracketDepth === 0 && angleDepth === 0) {
        return j;
      }
    }
    j++;
  }
  return tokens.length;
}

function matchPrintlnLiteral(tokens: RustToken[], i: number): string | null {
  if (
    tokens[i]?.kind === 'ident' &&
    tokens[i].text === 'println' &&
    tokens[i + 1]?.kind === 'punct' &&
    tokens[i + 1].text === '!' &&
    tokens[i + 2]?.kind === 'punct' &&
    tokens[i + 2].text === '(' &&
    tokens[i + 3]?.kind === 'str'
  ) {
    const after = tokens[i + 4];
    const afterComma = tokens[i + 5];
    if (
      (after?.kind === 'punct' && after.text === ')') ||
      (after?.kind === 'punct' && after.text === ',' && afterComma?.kind === 'punct' && afterComma.text === ')')
    ) {
      return tokens[i + 3].text;
    }
  }
  return null;
}

function extractUniqueUnattributedMain(tokens: RustToken[]): { tokens: RustToken[] } | { error: string } {
  let mainTokens: RustToken[] | null = null;
  let mainCount = 0;
  let attributedMain = false;
  let pendingOuterAttr = false;
  for (let i = 0; i < tokens.length; i++) {
    const tok = tokens[i];
    if (
      tok.kind === 'punct' &&
      tok.text === '#' &&
      tokens[i + 1]?.kind === 'punct' &&
      tokens[i + 1].text === '!' &&
      tokens[i + 2]?.kind === 'punct' &&
      tokens[i + 2].text === '['
    ) {
      i = skipBalancedTokens(tokens, i + 2, '[', ']');
      continue;
    }
    if (tok.kind === 'punct' && tok.text === '#' && tokens[i + 1]?.kind === 'punct' && tokens[i + 1].text === '[') {
      pendingOuterAttr = true;
      i = skipBalancedTokens(tokens, i + 1, '[', ']');
      continue;
    }
    if (tok.kind === 'punct' && tok.text === '{') {
      i = skipBalancedTokens(tokens, i, '{', '}');
      pendingOuterAttr = false;
      continue;
    }
    if (tok.kind === 'punct' && tok.text === ';') {
      pendingOuterAttr = false;
      continue;
    }
    if (
      tok.kind === 'ident' &&
      tok.text === 'fn' &&
      tokens[i + 1]?.kind === 'ident' &&
      rustIdentName(tokens[i + 1]) === 'main' &&
      tokens[i + 2]?.kind === 'punct' &&
      tokens[i + 2].text === '('
    ) {
      mainCount++;
      if (pendingOuterAttr) attributedMain = true;
      const closeParen = skipBalancedTokens(tokens, i + 2, '(', ')');
      const bodyStart = findFnBodyStart(tokens, closeParen + 1);
      if (bodyStart < tokens.length && tokens[bodyStart].kind === 'punct' && tokens[bodyStart].text === '{') {
        const bodyEnd = skipBalancedTokens(tokens, bodyStart, '{', '}');
        if (bodyEnd < tokens.length && closeParen === i + 3) {
          mainTokens = tokens.slice(bodyStart + 1, bodyEnd);
        }
        i = bodyEnd;
      } else {
        i = bodyStart;
      }
      pendingOuterAttr = false;
    }
  }
  if (attributedMain) return { error: 'fn main() must be unconditional (no attributes)' };
  if (mainCount !== 1 || !mainTokens) {
    return { error: mainCount > 1 ? 'multiple fn main() definitions' : 'missing fn main()' };
  }
  return { tokens: mainTokens };
}

function checkMainStagingDirectives(
  code: string,
  envName: string,
  cfgName: string,
): { error?: string; hasEnv: boolean; hasCfg: boolean } {
  const main = extractUniqueUnattributedMain(tokenizeRust(code));
  if ('error' in main) return { error: main.error, hasEnv: false, hasCfg: false };
  const mainTokens = main.tokens;
  const envDir = `cargo:rerun-if-env-changed=${envName}`;
  const cfgDir = `cargo:rustc-cfg=${cfgName}`;
  let hasEnv = false;
  let hasCfg = false;
  const stagingVars = new Set<string>();
  const hasNegationOrFalse = (slice: RustToken[]): boolean => {
    for (let k = 0; k < slice.length; k++) {
      if (slice[k].kind === 'ident' && slice[k].text === 'false') return true;
      if (slice[k].kind === 'punct' && slice[k].text === '!') {
        const prev = slice[k - 1];
        if (!prev || prev.kind !== 'ident') return true;
      }
    }
    return false;
  };
  const readsStagingEnv = (slice: RustToken[]): boolean =>
    slice.some((t) => t.kind === 'str' && t.text === envName) &&
    slice.some((t) => t.kind === 'ident' && (t.text === 'var' || t.text === 'var_os'));
  const isValidStagingCond = (cond: RustToken[]): boolean => {
    if (cond.length === 0 || hasNegationOrFalse(cond)) return false;
    return readsStagingEnv(cond) || cond.some((t) => t.kind === 'ident' && stagingVars.has(rustIdentName(t)));
  };
  for (let i = 0; i < mainTokens.length; i++) {
    const tok = mainTokens[i];
    if (tok.kind === 'ident' && tok.text === 'return') break;
    if (tok.kind === 'punct' && tok.text === '{') {
      i = skipBalancedTokens(mainTokens, i, '{', '}');
      continue;
    }
    if (tok.kind === 'ident' && tok.text === 'let') {
      const nameIdx =
        mainTokens[i + 1]?.kind === 'ident' && mainTokens[i + 1].text === 'mut' ? i + 2 : i + 1;
      if (mainTokens[nameIdx]?.kind === 'ident') {
        const varName = rustIdentName(mainTokens[nameIdx]);
        let j = nameIdx + 1;
        const initTokens: RustToken[] = [];
        while (j < mainTokens.length) {
          const t = mainTokens[j];
          if (t.kind === 'punct' && t.text === ';') break;
          if (t.kind === 'punct' && t.text === '{') {
            j = skipBalancedTokens(mainTokens, j, '{', '}');
            j++;
            continue;
          }
          initTokens.push(t);
          j++;
        }
        if (varName !== '_' && readsStagingEnv(initTokens) && !hasNegationOrFalse(initTokens)) {
          stagingVars.add(varName);
        } else {
          stagingVars.delete(varName);
        }
        i = j;
        continue;
      }
    }
    if (
      tok.kind === 'ident' &&
      tok.text === 'if' &&
      !(mainTokens[i - 1]?.kind === 'ident' && mainTokens[i - 1].text === 'else')
    ) {
      let j = i + 1;
      let parenDepth = 0;
      let bracketDepth = 0;
      while (j < mainTokens.length) {
        const t = mainTokens[j];
        if (t.kind === 'punct') {
          if (t.text === '(') parenDepth++;
          else if (t.text === ')') parenDepth = Math.max(0, parenDepth - 1);
          else if (t.text === '[') bracketDepth++;
          else if (t.text === ']') bracketDepth = Math.max(0, bracketDepth - 1);
          else if (t.text === '{' && parenDepth === 0 && bracketDepth === 0) break;
        }
        j++;
      }
      if (j < mainTokens.length && mainTokens[j].kind === 'punct' && mainTokens[j].text === '{') {
        const condTokens = mainTokens.slice(i + 1, j);
        const blockEnd = skipBalancedTokens(mainTokens, j, '{', '}');
        if (blockEnd < mainTokens.length && isValidStagingCond(condTokens)) {
          const thenTokens = mainTokens.slice(j + 1, blockEnd);
          for (let k = 0; k < thenTokens.length; k++) {
            const tt = thenTokens[k];
            if (tt.kind === 'ident' && tt.text === 'return') break;
            if (tt.kind === 'punct' && tt.text === '{') {
              k = skipBalancedTokens(thenTokens, k, '{', '}');
              continue;
            }
            if (matchPrintlnLiteral(thenTokens, k) === cfgDir) {
              hasCfg = true;
            }
          }
        }
        i = blockEnd;
        continue;
      }
    }
    if (matchPrintlnLiteral(mainTokens, i) === envDir) {
      hasEnv = true;
    }
  }
  return { hasEnv, hasCfg };
}

function stagingBuildScripts(root: string): Row {
  const dirs = ['src-tauri'];
  const cratesDir = join(root, 'crates');
  if (existsSync(cratesDir)) {
    for (const entry of readdirSync(cratesDir, { withFileTypes: true })) {
      if (entry.isDirectory()) dirs.push(`crates/${entry.name}`);
    }
  }
  const walkRs = (dir: string): string[] => {
    const abs = join(root, dir);
    if (!existsSync(abs)) return [];
    return readdirSync(abs, { withFileTypes: true }).flatMap((entry) => {
      const rel = `${dir}/${entry.name}`;
      if (entry.isDirectory() && !['target', 'node_modules'].includes(entry.name)) return walkRs(rel);
      return !entry.isDirectory() && entry.name.endsWith('.rs') ? [rel] : [];
    });
  };
  const bad: string[] = [];
  let checked = 0;
  for (const crateDir of dirs.sort()) {
    const srcDir = `${crateDir}/src`;
    const rsFiles = walkRs(srcDir);
    const mentions = rsFiles.some((f) =>
      tokenizeRust(readFileSync(join(root, f), 'utf8')).some(
        (t) => t.kind === 'ident' && rustIdentName(t) === STAGING_SOURCE.cfg
      )
    );
    if (!mentions) continue;
    checked++;
    let buildRel = 'build.rs';
    const manifestPath = join(root, crateDir, 'Cargo.toml');
    if (existsSync(manifestPath)) {
      let parsed: Record<string, any>;
      try {
        parsed = Bun.TOML.parse(readFileSync(manifestPath, 'utf8')) as Record<string, any>;
      } catch (err) {
        bad.push(`${crateDir}/Cargo.toml failed to parse: ${String(err)}`);
        continue;
      }
      const pkgBuild = parsed?.package?.build;
      if (pkgBuild === false) {
        bad.push(`${crateDir}/Cargo.toml disables build script (package.build = false)`);
        continue;
      }
      if (typeof pkgBuild === 'string' && pkgBuild.trim().length > 0) {
        buildRel = pkgBuild.trim();
      }
    }
    const buildRs = join(root, crateDir, buildRel);
    if (!existsSync(buildRs)) {
      bad.push(`${crateDir}/${buildRel} missing`);
      continue;
    }
    const res = checkMainStagingDirectives(
      readFileSync(buildRs, 'utf8'),
      STAGING_SOURCE.env,
      STAGING_SOURCE.cfg,
    );
    if (res.error) {
      bad.push(`${crateDir}/${buildRel} ${res.error}`);
      continue;
    }
    const envDir = `cargo:rerun-if-env-changed=${STAGING_SOURCE.env}`;
    const cfgDir = `cargo:rustc-cfg=${STAGING_SOURCE.cfg}`;
    if (!res.hasEnv) {
      bad.push(`${crateDir}/${buildRel} fn main() missing top-level println!("${envDir}")`);
    }
    if (!res.hasCfg) {
      bad.push(`${crateDir}/${buildRel} fn main() missing conditional println!("${cfgDir}")`);
    }
  }
  return {
    check: STAGING_BUILD_RS_CHECK,
    ok: bad.length === 0,
    detail: bad.length ? bad.join('; ') : `${checked} crate(s) verified`,
  };
}

function stagingSource(root: string, files: string[]): Row {
  const allowed = (file: string) => file.startsWith('crates/kalem-sync-shell/src/') ||
    file === 'crates/kalem-sync-shell/build.rs' ||
    file === 'crates/kalem-net/build.rs' ||
    file === 'crates/kalem-net/src/lib.rs' ||
    file === 'crates/kalem-net/src/secret_store.rs' ||
    file === 'crates/kalem-publish/build.rs' ||
    file === 'crates/kalem-publish/src/lib.rs' ||
    file === 'src-tauri/build.rs' || file === 'scripts/build-staging.sh';
  const cfgOnlyAllowed = (file: string) => file === 'src-tauri/src/lib.rs';
  const walk = (dir: string): string[] => {
    if (!existsSync(join(root, dir))) return [];
    return readdirSync(join(root, dir), { withFileTypes: true }).flatMap((entry) => {
      const file = `${dir}/${entry.name}`;
      if (entry.isDirectory() && !['target', 'node_modules'].includes(entry.name)) return walk(file);
      return entry.isDirectory() ? [] : [file];
    });
  };
  const candidates = new Set([...files, ...SHIPPED_SOURCE.flatMap(walk),
    ...readdirSync(root).filter((file) => file.startsWith('.env'))]);
  const needles = Object.entries(STAGING_SOURCE).map(([name, value]) =>
    ({ name, narrow: Buffer.from(value), wide: Buffer.from(value, 'utf16le') }));
  const holders: string[] = [];
  for (const file of candidates) {
    if (allowed(file)) continue;
    const shipped = SHIPPED_SOURCE.some((dir) => file.startsWith(`${dir}/`)) ||
      file.startsWith('.env') || /^src-tauri\/tauri[^/]*\.json$/.test(file);
    if (!shipped && !/\.(?:rs|toml|json|jsonc|[cm]?[jt]s|svelte|sh|html|css|ya?ml|ps1|nsi)$/.test(file)) continue;
    const path = join(root, file);
    if (!existsSync(path)) continue;
    const contents = readFileSync(path);
    const hits = needles
      .filter(({ name, narrow, wide }) => !(cfgOnlyAllowed(file) && name === 'cfg') && (contents.includes(narrow) || contents.includes(wide)))
      .map(({ name }) => name);
    if (hits.length) holders.push(`${file} (${hits.join(', ')})`);
  }
  return { check: STAGING_CHECK, ok: holders.length === 0, detail: holders.join(', ') || 'only the allowed source files' };
}

const GUIDE_RS = 'src-tauri/src/core/guide.rs';
const GUIDE_DIR = 'src-tauri/resources/guide';
const GUIDE_CHECK = 'GUIDE_VERSION bumped when guide scenes change';

function parseGuideVersions(source: string): { base: number; syncOffset: number; android: number | null } | null {
  const base = /\bconst\s+BASE_GUIDE_VERSION\s*:\s*u32\s*=\s*(\d+)\s*;/.exec(source)?.[1];
  const syncOffset = /\bpub\s+const\s+GUIDE_VERSION\s*:\s*u32\s*=\s*BASE_GUIDE_VERSION\s*\+\s*if\s+cfg!\(\s*feature\s*=\s*"sync"\s*\)\s*\{\s*(\d+)\s*\}\s*else\s*\{\s*0\s*\}\s*;/.exec(source)?.[1];
  const android = /\bconst\s+ANDROID_GUIDE_VERSION\s*:\s*u32\s*=\s*(\d+)\s*;/.exec(source)?.[1];
  if (base === undefined || syncOffset === undefined) return null;
  return { base: Number(base), syncOffset: Number(syncOffset), android: android === undefined ? null : Number(android) };
}

function isAndroidGuideScene(relPath: string): boolean {
  const name = relPath.slice(relPath.lastIndexOf('/') + 1);
  return name.endsWith('.android.md');
}

function isSyncGuideScene(relPath: string): boolean {
  const name = relPath.slice(relPath.lastIndexOf('/') + 1);
  return name.endsWith('.sync.md') || name.startsWith('13-');
}

function checkGuideVersionBump(changedScenes: string[], prevSource: string, curSource: string): Row {
  const cur = parseGuideVersions(curSource);
  if (!cur) return { check: GUIDE_CHECK, ok: false, detail: `could not parse versions in ${GUIDE_RS}` };
  if (cur.syncOffset <= 0) return { check: GUIDE_CHECK, ok: false, detail: `Sync offset must stay > 0 (got ${cur.syncOffset})` };
  const scenes = changedScenes.filter((f) => f.endsWith('.md'));
  if (scenes.length === 0) return { check: GUIDE_CHECK, ok: true, detail: `no guide scenes changed (base ${cur.base}, sync ${cur.base + cur.syncOffset}, android ${cur.android ?? 0})` };
  const prev = parseGuideVersions(prevSource);
  if (!prev) return { check: GUIDE_CHECK, ok: false, detail: `could not parse baseline versions in ${GUIDE_RS}` };
  const androidChanged = scenes.some((f) => isAndroidGuideScene(f));
  const nonAndroid = scenes.filter((f) => !isAndroidGuideScene(f));
  const baseChanged = nonAndroid.some((f) => !isSyncGuideScene(f));
  const syncChanged = nonAndroid.some((f) => isSyncGuideScene(f));
  const problems: string[] = [];
  if (baseChanged && cur.base <= prev.base) {
    problems.push(`base guide scene changed without bumping BASE_GUIDE_VERSION (still ${cur.base})`);
  }
  if (syncChanged && cur.base + cur.syncOffset <= prev.base + prev.syncOffset) {
    problems.push(`Sync guide scene changed without bumping GUIDE_VERSION (still ${cur.base + cur.syncOffset})`);
  }
  if (androidChanged) {
    const prevAndroid = prev.android ?? 0;
    const curAndroid = cur.android ?? 0;
    if (curAndroid <= prevAndroid) {
      problems.push(`Android guide scene changed without bumping ANDROID_GUIDE_VERSION (still ${curAndroid})`);
    }
  }
  return {
    check: GUIDE_CHECK,
    ok: problems.length === 0,
    detail: problems.length
      ? `${problems.join('; ')} — changed: ${scenes.join(', ')}`
      : `bumped ${prev.base}/${prev.base + prev.syncOffset}/a${prev.android ?? 0} -> ${cur.base}/${cur.base + cur.syncOffset}/a${cur.android ?? 0} (${scenes.length} scene file(s))`,
  };
}

function gitText(root: string, args: string[]): string | null {
  try {
    return execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
  } catch {
    return null;
  }
}

function guideVersionBump(root: string): Row {
  const curPath = join(root, GUIDE_RS);
  if (!existsSync(curPath)) return { check: GUIDE_CHECK, ok: false, detail: `missing ${GUIDE_RS}` };
  const curSource = readFileSync(curPath, 'utf8');
  const mergeBase = gitText(root, ['merge-base', 'origin/main', 'HEAD'])?.trim();
  const baseRef = mergeBase || (gitText(root, ['rev-parse', '--verify', '--quiet', 'HEAD']) ? 'HEAD' : null);
  if (!baseRef) return checkGuideVersionBump([], curSource, curSource);
  const prevSource = gitText(root, ['show', `${baseRef}:${GUIDE_RS}`]);
  if (prevSource === null) return checkGuideVersionBump([], curSource, curSource);
  const diffOut = gitText(root, ['diff', '--name-only', '-z', baseRef, '--', GUIDE_DIR]) ?? '';
  const untrackedOut = gitText(root, ['ls-files', '--others', '--exclude-standard', '-z', '--', GUIDE_DIR]) ?? '';
  const changed = [...new Set([...diffOut.split('\0'), ...untrackedOut.split('\0')].filter(Boolean))];
  return checkGuideVersionBump(changed, prevSource, curSource);
}

function tracked(root: string): string[] {
  return execFileSync('git', ['ls-files', '-z'], { cwd: root, encoding: 'utf8' }).split('\0').filter(Boolean);
}

function report(rows: Row[]): number {
  for (const r of rows) console.log(`${r.ok ? 'ok  ' : 'FAIL'} ${r.check.padEnd(48)} ${r.detail}`);
  const bad = rows.filter((r) => !r.ok).length;
  console.log(bad ? `update config: ${bad} FAILED` : 'update config: ok');
  return bad ? 1 : 0;
}

const CSP_SHA256 = 'fad3fbd733ae5956d9b114cd95deba68e5aa865c8f22091a1f000309fbb8adc9';
const UPDATE_COMMANDS = ['update_status', 'update_settings_set', 'update_check', 'update_install', 'update_take_restart'];

const COPY = ['package.json', 'Cargo.toml', 'src-tauri/tauri.conf.json', 'src-tauri/tauri.ai.conf.json', 'src-tauri/tauri.update-test.conf.json', 'src/lib/ipc/types/commands.ts', 'src/lib/ipc/types/ai-commands.ts', 'src-tauri/Cargo.toml', 'Cargo.lock', `src-tauri/${AI_HOOK}`, STUB_CONFIG, UPDATE_STORE, UPDATE_SMOKE_MJS, ...TEST_KEYS.map((k) => `${k}.pub`), ...TEST_KEYS];

function selfTest(root = '.'): number {
  const tmp = mkdtempSync(join(tmpdir(), 'kalem-update-config-'));
  let failed = 0;
  try {
    let n = 0;
    const world = (mutate?: (dir: string) => void, extraTracked: string[] = []) => {
      const d = join(tmp, `w${n++}`);
      for (const f of COPY) {
        if (!existsSync(join(root, f))) continue;
        mkdirSync(dirname(join(d, f)), { recursive: true });
        writeFileSync(join(d, f), readFileSync(join(root, f)));
      }
      mkdirSync(join(d, 'src-tauri/capabilities'), { recursive: true });
      for (const f of readdirSync(join(root, 'src-tauri/capabilities'))) writeFileSync(join(d, 'src-tauri/capabilities', f), readFileSync(join(root, 'src-tauri/capabilities', f)));
      mkdirSync(join(d, REAL_DIR), { recursive: true });
      for (const f of readdirSync(join(root, REAL_DIR)).filter((n) => n.endsWith('.sh'))) {
        writeFileSync(join(d, REAL_DIR, f), readFileSync(join(root, REAL_DIR, f)));
      }
      mutate?.(d);
      const files = [...COPY.filter((f) => existsSync(join(d, f))), ...extraTracked];
      return [...runChecks(d, files), stagingSource(d, files), stagingBuildScripts(d)];
    };
    const editJson = (d: string, rel: string, f: (o: Record<string, any>) => void) => {
      const o = JSON.parse(readFileSync(join(d, rel), 'utf8'));
      f(o);
      writeFileSync(join(d, rel), JSON.stringify(o, null, 2));
    };
    const expect = (name: string, rows: Row[], check: string | null, detail?: RegExp) => {
      const bad = rows.filter((r) => !r.ok);
      const hit = check === null ? bad.length === 0 :
        bad.some((row) => row.check === check && (!detail || detail.test(row.detail)));
      console.log(`${hit ? 'ok  ' : 'FAIL'} ${name}${hit ? '' : `: failing ${JSON.stringify(bad)}`}`);
      if (!hit) failed++;
    };
    const sourceControls = ['https://' + 'sync-staging.' + 'kalem.ink',
      'sync-staging.' + 'kalem.ink', 'kalem_' + 'staging', 'KALEM_SYNC_' + 'STAGING'];
    const sourceForms = ['URL', 'host', 'cfg', 'env'];
    const canonicalBuildRs = `fn main() { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } }\n`;
    for (const [i, value] of sourceControls.entries()) {
      const file = 'src-tauri/src/elsewhere.rs';
      for (const allowed of ['crates/kalem-sync-shell/src/local.rs', 'crates/kalem-sync-shell/build.rs', 'crates/kalem-net/build.rs', 'crates/kalem-publish/build.rs', 'src-tauri/build.rs', 'scripts/build-staging.sh', file]) {
        const rows = world((d) => {
          mkdirSync(dirname(join(d, allowed)), { recursive: true });
          writeFileSync(join(d, allowed), value);
          if (allowed === 'crates/kalem-sync-shell/src/local.rs' && i === 2) {
            writeFileSync(join(d, 'crates/kalem-sync-shell/build.rs'), canonicalBuildRs);
          }
        }, [allowed]);
        expect(`staging source value ${i + 1} in ${allowed}`, rows, allowed === file ? STAGING_CHECK : null,
          new RegExp(`[(, ]${sourceForms[i]}[,)]`));
      }
    }
    expect('src-tauri/src/lib.rs allows cfg check with matching build.rs', world((d) => {
      mkdirSync(join(d, 'src-tauri/src'), { recursive: true });
      writeFileSync(join(d, 'src-tauri/src/lib.rs'), `const _: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'src-tauri/build.rs'), canonicalBuildRs);
    }), null);
    expect('src-tauri/src/lib.rs still rejects staging host', world((d) => {
      mkdirSync(join(d, 'src-tauri/src'), { recursive: true });
      writeFileSync(join(d, 'src-tauri/src/lib.rs'), sourceControls[1]);
    }), STAGING_CHECK);
    expect('crate using staging cfg without build.rs fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with incomplete build.rs fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with commented-out directive fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() {\n// println!("cargo:rerun-if-env-changed=${sourceControls[3]}");\nif std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); }\n}\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with build = false fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/Cargo.toml'), '[package]\nname = "kalem-net"\nbuild = false\n');
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), canonicalBuildRs);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with quoted "build" = false fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/Cargo.toml'), '[package]\nname = "kalem-net"\n"build" = false\n');
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), canonicalBuildRs);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with custom build script pointing elsewhere fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/Cargo.toml'), '[package]\nname = "kalem-net"\nbuild = "other.rs"\n');
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), canonicalBuildRs);
      writeFileSync(join(d, 'crates/kalem-net/other.rs'), 'fn main() {}\n');
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with directives only in dead fn fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() {}\nfn dead() { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with directives only in nested dead fn fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { fn dead() { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } } }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with directives only in if false block fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { if false { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } } }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with directives only in if (false) block fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { if (false) { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } } }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with directives only in raw string fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { let _ = r#"println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); println!("cargo:rustc-cfg=${sourceControls[2]}");"#; }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with nested dead fn taking fn() param fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { fn dead(_: fn()) { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } } }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with nested dead fn with where clause fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { fn dead<T>() where T: Copy { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } } }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with nested dead fn const-generic where bound fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { fn dead<T>() where T: Bound<{ 0 }> { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } } }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with nested dead fn macro return type fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { fn dead() -> ret! {} { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } } }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with cfg-disabled r#main before empty main fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `#[cfg(any())] fn r#main() { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } }\nfn main() {}\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with unconditional rustc-cfg fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); println!("cargo:rustc-cfg=${sourceControls[2]}"); }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using raw-ident staging cfg without build.rs fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(r#${sourceControls[2]});\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with escaped quote char adjacent to brace passes', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { let _ = ['\\'','}']; println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } }\n`);
    }), null);
    expect('crate using staging cfg with brace literal inside if false block fails', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { if false { let _ = "}"; println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } } }\n`);
    }), STAGING_BUILD_RS_CHECK);
    expect('crate using staging cfg with string ending in r before directives passes', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { let _ = "error"; println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } }\n`);
    }), null);
    expect('crate using staging cfg with raw string containing closing brace before directives passes', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), `fn main() { let _ = r#"}"#; println!("cargo:rerun-if-env-changed=${sourceControls[3]}"); if std::env::var("${sourceControls[3]}").as_deref() == Ok("1") { println!("cargo:rustc-cfg=${sourceControls[2]}"); } }\n`);
    }), null);
    expect('crate using staging cfg with complete build.rs passes', world((d) => {
      mkdirSync(join(d, 'crates/kalem-net/src'), { recursive: true });
      writeFileSync(join(d, 'crates/kalem-net/src/lib.rs'), `pub const X: bool = cfg!(${sourceControls[2]});\n`);
      writeFileSync(join(d, 'crates/kalem-net/build.rs'), canonicalBuildRs);
    }), null);
    for (const file of ['public/public-asset.txt', 'src-tauri/nsis/local.nsh',
      '.cargo/config.local.toml', 'src-tauri/.cargo/config.toml']) {
      const value = file.includes('.cargo/') ? `[env]\n${sourceControls[3]} = "1"` : sourceControls[1];
      expect(`staging source in ${file}`, world((d) => {
        mkdirSync(dirname(join(d, file)), { recursive: true });
        writeFileSync(join(d, file), value);
      }), STAGING_CHECK);
    }
    expect('the repo as it is passes', world(), null);
    expect('dangerousInsecureTransportProtocol planted', world((d) => editJson(d, 'src-tauri/tauri.conf.json', (o) => (o.plugins.updater.dangerousInsecureTransportProtocol = true))), 'tauri.conf.json updater');
    expect('the test pubkey swapped in', world((d) => editJson(d, 'src-tauri/tauri.conf.json', (o) => (o.plugins.updater.pubkey = readFileSync(join(d, `${TEST_KEYS[0]}.pub`), 'utf8').trim()))), 'tauri.conf.json updater');
    expect('the test pubkey planted in the stub installer', world((d) => {
      const f = join(d, STUB_CONFIG);
      const testPub = readFileSync(join(d, `${TEST_KEYS[0]}.pub`), 'utf8').trim();
      writeFileSync(f, readFileSync(f, 'utf8').replace(/pub const RELEASE_PUBKEY: &str = "[^"]+";/, `pub const RELEASE_PUBKEY: &str = "${testPub}";`));
    }), STUB_PUBKEY_CHECK);
    expect('a drifted pubkey in the stub installer', world((d) => {
      const f = join(d, STUB_CONFIG);
      writeFileSync(f, readFileSync(f, 'utf8').replace(/pub const RELEASE_PUBKEY: &str = "[^"]+";/, 'pub const RELEASE_PUBKEY: &str = "ZHJpZnRlZA==";'));
    }), STUB_PUBKEY_CHECK);
    expect('requireSignedVersion off', world((d) => editJson(d, 'src-tauri/tauri.conf.json', (o) => (o.plugins.updater.requireSignedVersion = false))), 'tauri.conf.json updater');
    expect('a loopback endpoint in the shipped config', world((d) => editJson(d, 'src-tauri/tauri.conf.json', (o) => (o.plugins.updater.endpoints = ['http://127.0.0.1:47613/alpha.json']))), 'shipped configs hold no test endpoint or CDP flag');
    const repoPlainEndpoint = endpointFor(channelFor(JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8')).version), 'plain');
    expect('the AI config pointing at the plain manifest', world((d) => editJson(d, 'src-tauri/tauri.ai.conf.json', (o) => (o.plugins.updater.endpoints = [repoPlainEndpoint]))), 'tauri.ai.conf.json updater');
    expect('a clean version with alpha endpoints fails', world((d) => {
      editJson(d, 'src-tauri/tauri.conf.json', (o) => {
        o.version = '0.2.0';
        o.plugins.updater.endpoints = [endpointFor('alpha', 'plain')];
      });
      editJson(d, 'src-tauri/tauri.ai.conf.json', (o) => {
        o.plugins.updater.endpoints = [endpointFor('alpha', 'ai')];
      });
    }), 'tauri.conf.json updater');
    expect('a prerelease version with stable endpoints fails', world((d) => {
      editJson(d, 'src-tauri/tauri.conf.json', (o) => {
        o.version = '0.3.0-beta.1';
        o.plugins.updater.endpoints = [endpointFor('stable', 'plain')];
      });
      editJson(d, 'src-tauri/tauri.ai.conf.json', (o) => {
        o.plugins.updater.endpoints = [endpointFor('stable', 'ai')];
      });
    }), 'tauri.conf.json updater');
    expect('a clean version with matching stable endpoints passes', world((d) => {
      const oldVersion = JSON.parse(readFileSync(join(d, 'src-tauri/tauri.conf.json'), 'utf8')).version as string;
      editJson(d, 'package.json', (o) => (o.version = '0.2.0'));
      editJson(d, 'src-tauri/tauri.conf.json', (o) => {
        o.version = '0.2.0';
        o.plugins.updater.endpoints = [endpointFor('stable', 'plain')];
      });
      editJson(d, 'src-tauri/tauri.ai.conf.json', (o) => {
        o.plugins.updater.endpoints = [endpointFor('stable', 'ai')];
      });
      for (const rel of ['Cargo.toml', 'Cargo.lock']) {
        writeFileSync(join(d, rel), readFileSync(join(d, rel), 'utf8').replaceAll(`"${oldVersion}"`, '"0.2.0"'));
      }
    }), null);
    expect('an update command in AI_COMMANDS', world((d) => {
      const f = join(d, 'src/lib/ipc/types/ai-commands.ts');
      writeFileSync(f, readFileSync(f, 'utf8').replace('[', '["update_check", '));
    }), 'update commands are in COMMANDS, not AI_COMMANDS');
    expect('a changed CSP', world((d) => editJson(d, 'src-tauri/tauri.conf.json', (o) => (o.app.security.csp += "; frame-src 'self'"))), 'the CSP matches the pinned policy');
    expect('updater:default granted', world((d) => editJson(d, 'src-tauri/capabilities/default.json', (o) => o.permissions.push('updater:default'))), 'no capability grants updater:*');
    expect('a version that differs in package.json', world((d) => editJson(d, 'package.json', (o) => (o.version = `${o.version}-drift`))), 'one version everywhere');
    expect('a copy of test.key under docs/', world((d) => {
      mkdirSync(join(d, 'docs'), { recursive: true });
      writeFileSync(join(d, 'docs/leak.txt'), readFileSync(join(d, TEST_KEYS[0])));
    }, ['docs/leak.txt']), 'no tracked secret key (but the two test keys)');
    expect('an overlay with the shipped identifier', world((d) => writeFileSync(join(d, 'src-tauri/tauri.update-test.conf.json'), JSON.stringify({ identifier: 'ink.kalem' }))), 'test overlays keep their own identifier');
    const baseOverlay = () => JSON.parse(readFileSync(join(root, 'src-tauri/tauri.update-test.conf.json'), 'utf8'));
    expect('the base overlay without an identifier', world((d) => {
      const o = baseOverlay();
      delete o.identifier;
      writeFileSync(join(d, 'src-tauri/tauri.update-test.conf.json'), JSON.stringify(o));
    }), 'test overlays keep their own identifier');
    expect("the base overlay's window drifting from the shipped one", world((d) => {
      const o = baseOverlay();
      o.app.windows[0].width = 999;
      writeFileSync(join(d, 'src-tauri/tauri.update-test.conf.json'), JSON.stringify(o));
    }), 'test overlays keep their own identifier');
    expect('update-smoke.mjs FIRST_CHECK_MS drift fails', world((d) => {
      const f = join(d, UPDATE_SMOKE_MJS);
      writeFileSync(f, readFileSync(f, 'utf8').replace(/const FIRST_CHECK_MS = [0-9_]+;/, 'const FIRST_CHECK_MS = 60_000;'));
    }), UPDATE_SMOKE_SYNC_CHECK);
    expect('update-smoke.mjs BEFORE_FIRST_CHECK_MS >= FIRST_CHECK_MS fails', world((d) => {
      const f = join(d, UPDATE_SMOKE_MJS);
      writeFileSync(f, readFileSync(f, 'utf8').replace(/const BEFORE_FIRST_CHECK_MS = [^;]+;/, 'const BEFORE_FIRST_CHECK_MS = 55_000;'));
    }), UPDATE_SMOKE_SYNC_CHECK);
    expect('update-smoke.mjs BEFORE_FIRST_CHECK_MS = FIRST_CHECK_MS fails', world((d) => {
      const f = join(d, UPDATE_SMOKE_MJS);
      writeFileSync(f, readFileSync(f, 'utf8').replace(/const BEFORE_FIRST_CHECK_MS = [^;]+;/, 'const BEFORE_FIRST_CHECK_MS = FIRST_CHECK_MS;'));
    }), UPDATE_SMOKE_SYNC_CHECK);
    expect('update-smoke.mjs hardcoded stale wait fails', world((d) => {
      const f = join(d, UPDATE_SMOKE_MJS);
      writeFileSync(f, readFileSync(f, 'utf8').replace('BEFORE_FIRST_CHECK_MS - (Date.now() - launchedAt)', '55_000 - (Date.now() - launchedAt)'));
    }), UPDATE_SMOKE_SYNC_CHECK);
    expect('update-smoke.mjs too-short automatic-check poll timeout fails', world((d) => {
      const f = join(d, UPDATE_SMOKE_MJS);
      writeFileSync(f, readFileSync(f, 'utf8').replace(/timeout:\s*[^\n]+?,\s*what:\s*'the automatic check'/, "timeout: 5_000, what: 'the automatic check'"));
    }), UPDATE_SMOKE_SYNC_CHECK);
    expect('e2e/real/*.sh missing < /dev/null on node_exe fails', world((d) => {
      const f = join(d, REAL_DIR, 'run-smoke.sh');
      writeFileSync(f, readFileSync(f, 'utf8').replace('smoke.mjs "${pass[@]}" < /dev/null', 'smoke.mjs "${pass[@]}"'));
    }), REAL_SH_STDIN_CHECK);
    expect('e2e/real/*.sh missing < /dev/null on direct powershell.exe fails', world((d) => {
      writeFileSync(join(d, REAL_DIR, 'probe.sh'), '#!/bin/bash\npowershell.exe -NoProfile -Command "Get-Date"\n');
    }), REAL_SH_STDIN_CHECK);
    expect('e2e/real/*.sh direct powershell.exe with < /dev/null passes', world((d) => {
      writeFileSync(join(d, REAL_DIR, 'probe.sh'), '#!/bin/bash\npowershell.exe -NoProfile -Command "Get-Date" < /dev/null\n');
    }), null);
    expect('e2e/real/*.sh command-substitution powershell.exe without < /dev/null fails', world((d) => {
      writeFileSync(join(d, REAL_DIR, 'probe.sh'), '#!/bin/bash\nout=$(powershell.exe -NoProfile -Command "Get-Date")\n');
    }), REAL_SH_STDIN_CHECK);
    expect('e2e/real/*.sh command-substitution with quoted parens and < /dev/null passes', world((d) => {
      writeFileSync(join(d, REAL_DIR, 'probe.sh'), '#!/bin/bash\nout=$(powershell.exe -NoProfile -Command "(Get-Date).Year" < /dev/null)\n');
    }), null);
    expect('e2e/real/*.sh if/env/mid-word-# prefix bypasses fail without < /dev/null', world((d) => {
      writeFileSync(join(d, REAL_DIR, 'probe.sh'), '#!/bin/bash\nlocal node_exe=node.exe\nif [ $# -gt 0 ] && env FOO=1 "$node_exe" smoke.mjs; then echo ok; fi\n');
    }), REAL_SH_STDIN_CHECK);
    expect('e2e/real/*.sh quoted < /dev/null cannot spoof missing stdin redirect', world((d) => {
      writeFileSync(join(d, REAL_DIR, 'probe.sh'), '#!/bin/bash\nnode.exe smoke.mjs "use < /dev/null"\n');
    }), REAL_SH_STDIN_CHECK);
    expect('e2e/real/*.sh unspaced </dev/null and heredoc body with node.exe pass', world((d) => {
      writeFileSync(join(d, REAL_DIR, 'probe.sh'), '#!/bin/bash\nnode.exe smoke.mjs</dev/null\ncat <<\'EOF\'\nnode.exe inside heredoc\nEOF\n');
    }), null);
    const guideSrc = (base: number, syncOffset: number, android?: number) =>
      `const BASE_GUIDE_VERSION: u32 = ${base};\npub const GUIDE_VERSION: u32 = BASE_GUIDE_VERSION + if cfg!(feature = "sync") { ${syncOffset} } else { 0 };\n${android === undefined ? '' : `const ANDROID_GUIDE_VERSION: u32 = ${android};\n`}`;
    expect('unchanged guide scenes pass', [checkGuideVersionBump([], guideSrc(5, 14, 1), guideSrc(5, 14, 1))], null);
    expect('base guide scene changed without bumping BASE_GUIDE_VERSION', [checkGuideVersionBump([`${GUIDE_DIR}/en/01-start-here.md`], guideSrc(5, 14, 1), guideSrc(5, 14, 1))], GUIDE_CHECK);
    expect('base guide scene changed with only Sync offset bumped', [checkGuideVersionBump([`${GUIDE_DIR}/en/01-start-here.md`], guideSrc(5, 14, 1), guideSrc(5, 15, 1))], GUIDE_CHECK);
    expect('base guide scene changed with BASE_GUIDE_VERSION bumped', [checkGuideVersionBump([`${GUIDE_DIR}/en/01-start-here.md`], guideSrc(5, 14, 1), guideSrc(6, 14, 1))], null);
    expect('Sync guide scene changed without bumping GUIDE_VERSION', [checkGuideVersionBump([`${GUIDE_DIR}/en/13-sync.md`], guideSrc(5, 14, 1), guideSrc(5, 14, 1))], GUIDE_CHECK);
    expect('Sync sibling scene changed without bumping GUIDE_VERSION', [checkGuideVersionBump([`${GUIDE_DIR}/id/07-history.sync.md`], guideSrc(5, 14, 1), guideSrc(5, 14, 1))], GUIDE_CHECK);
    expect('Sync guide scene changed with Sync offset bumped', [checkGuideVersionBump([`${GUIDE_DIR}/en/13-sync.md`], guideSrc(5, 14, 1), guideSrc(5, 15, 1))], null);
    expect('Sync guide scene changed with BASE_GUIDE_VERSION bumped', [checkGuideVersionBump([`${GUIDE_DIR}/en/13-sync.md`], guideSrc(5, 14, 1), guideSrc(6, 14, 1))], null);
    expect('Android guide scene changed without bumping ANDROID_GUIDE_VERSION', [checkGuideVersionBump([`${GUIDE_DIR}/en/01-start-here.android.md`], guideSrc(5, 14, 1), guideSrc(5, 14, 1))], GUIDE_CHECK);
    expect('Android guide scene introduced with ANDROID_GUIDE_VERSION = 1 passes without bumping BASE', [checkGuideVersionBump([`${GUIDE_DIR}/en/01-start-here.android.md`], guideSrc(5, 14), guideSrc(5, 14, 1))], null);
    expect('Android guide scene changed with ANDROID_GUIDE_VERSION bumped passes without bumping BASE', [checkGuideVersionBump([`${GUIDE_DIR}/en/01-start-here.android.md`], guideSrc(5, 14, 1), guideSrc(5, 14, 2))], null);
    expect('zero Sync offset fails', [checkGuideVersionBump([], guideSrc(5, 14, 1), guideSrc(5, 0, 1))], GUIDE_CHECK);
    const guideRepo = join(tmp, 'guide-git');
    mkdirSync(join(guideRepo, 'src-tauri/src/core'), { recursive: true });
    mkdirSync(join(guideRepo, `${GUIDE_DIR}/en`), { recursive: true });
    writeFileSync(join(guideRepo, GUIDE_RS), guideSrc(5, 14));
    writeFileSync(join(guideRepo, `${GUIDE_DIR}/en/13-sync.md`), '# Sync\n');
    execFileSync('git', ['init', '-q'], { cwd: guideRepo });
    execFileSync('git', ['add', '.'], { cwd: guideRepo });
    execFileSync('git', ['-c', 'user.name=test', '-c', 'user.email=test@example.com', '-c', 'commit.gpgsign=false', 'commit', '-q', '-m', 'init'], { cwd: guideRepo });
    expect('git guide repo clean passes', [guideVersionBump(guideRepo)], null);
    writeFileSync(join(guideRepo, `${GUIDE_DIR}/en/13-sync.md`), '# Sync updated\n');
    expect('git guide repo dirty Sync scene without bump fails', [guideVersionBump(guideRepo)], GUIDE_CHECK);
    writeFileSync(join(guideRepo, GUIDE_RS), guideSrc(5, 15));
    expect('git guide repo dirty Sync scene with bump passes', [guideVersionBump(guideRepo)], null);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
  console.log(failed ? `self-test: ${failed} FAILED` : 'self-test: ok');
  return failed ? 1 : 0;
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  if (args.includes('--self-test')) process.exit(selfTest());
  const files = tracked('.');
  const untracked = execFileSync('git', ['ls-files', '--others', '--exclude-standard', '-z'], { encoding: 'utf8' }).split('\0').filter(Boolean);
  process.exit(report([...runChecks('.', files), stagingSource('.', [...files, ...untracked]), stagingBuildScripts('.'), guideVersionBump('.')]));
}
