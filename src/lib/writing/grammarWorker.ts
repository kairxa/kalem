import { dedupeLints, maskForGrammar, splitParagraphs, type GrammarLint } from './text';

export interface WorkerConfig {
  dialect: 'american' | 'british' | 'canadian' | 'australian';
  preset: 'fiction' | 'standard';
  customWords: string[];
  ignoredRules: string[];
}

export type WorkerRequest =
  | { type: 'init'; wasmBase64: string; config: WorkerConfig }
  | { type: 'configure'; config: WorkerConfig }
  | { type: 'lint'; docId: string; seq: number; body: string };

export type WorkerResponse =
  | { type: 'ready' }
  | { type: 'error'; message: string }
  | { type: 'lints'; docId: string; seq: number; body: string; lints: GrammarLint[]; skippedIndonesian: number };

interface HarperExports {
  memory: WebAssembly.Memory;
  alloc: (len: number) => number;
  dealloc: (ptr: number, len: number) => void;
  result_ptr: () => number;
  result_len: () => number;
  configure: (ptr: number, len: number) => number;
  lint_paragraphs: (ptr: number, len: number) => number;
}

const MOCK_HEADER = 'AGFzbQEAAA==';
const CACHE_LIMIT = 2000;

let wasmExp: HarperExports | null = null;
let mockMode = false;
let currentConfig: WorkerConfig = {
  dialect: 'american',
  preset: 'fiction',
  customWords: [],
  ignoredRules: [],
};
let cache = new Map<string, GrammarLint[]>();

const encoder = new TextEncoder();
const decoder = new TextDecoder();

function decodeBase64(b64: string): Uint8Array {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes;
}

function callWasmJson(exp: HarperExports, fn: 'configure' | 'lint_paragraphs', payload: unknown): string | null {
  const bytes = encoder.encode(JSON.stringify(payload));
  const ptr = exp.alloc(bytes.length);
  new Uint8Array(exp.memory.buffer, ptr, bytes.length).set(bytes);
  const rc = exp[fn](ptr, bytes.length);
  exp.dealloc(ptr, bytes.length);
  if (rc !== 0) return null;
  if (fn === 'configure') return '';
  const outPtr = exp.result_ptr();
  const outLen = exp.result_len();
  return decoder.decode(new Uint8Array(exp.memory.buffer, outPtr, outLen));
}

function configureWasm(cfg: WorkerConfig): void {
  currentConfig = cfg;
  cache.clear();
  if (!wasmExp) return;
  callWasmJson(wasmExp, 'configure', {
    dialect: cfg.dialect,
    preset: cfg.preset,
    custom_words: cfg.customWords,
    ignored_rules: cfg.ignoredRules,
  });
}

const MOCK_TYPOS: Record<string, string[]> = {
  teh: ['the'],
  recieve: ['receive'],
  seperate: ['separate'],
  definately: ['definitely'],
  occured: ['occurred'],
  wierd: ['weird'],
  untill: ['until'],
  langauge: ['language'],
};

function lintParagraphMock(text: string, offset: number, cfg: WorkerConfig): GrammarLint[] {
  const ignored = new Set(cfg.ignoredRules);
  const custom = new Set(cfg.customWords.map((w) => w.toLowerCase()));
  const out: GrammarLint[] = [];

  if (!ignored.has('SpellCheck')) {
    for (const m of text.matchAll(/\b([A-Za-z]+)\b/g)) {
      const word = m[1];
      const lc = word.toLowerCase();
      if (custom.has(lc)) continue;
      const fix = MOCK_TYPOS[lc];
      if (fix && m.index !== undefined) {
        out.push({
          from: offset + m.index,
          to: offset + m.index + word.length,
          kind: 'spelling',
          rule: 'SpellCheck',
          message: `Did you mean to spell “${word}” this way?`,
          suggestions: fix.map((f) => (word[0] >= 'A' && word[0] <= 'Z' ? f[0].toUpperCase() + f.slice(1) : f)),
        });
      }
    }
  }

  if (!ignored.has('AnA')) {
    for (const m of text.matchAll(/\b(an)\s+([bcdfgjklmnpqrstvwxyz][a-z]*)\b/gi)) {
      if (m.index === undefined) continue;
      const art = m[1];
      out.push({
        from: offset + m.index,
        to: offset + m.index + art.length,
        kind: 'grammar',
        rule: 'AnA',
        message: 'Use “a” before a consonant sound.',
        suggestions: [art[0] === 'A' ? 'A' : 'a'],
      });
    }
  }

  if (!ignored.has('RepeatedWords')) {
    for (const m of text.matchAll(/\b([A-Za-z]{2,})\s+\1\b/gi)) {
      if (m.index === undefined) continue;
      out.push({
        from: offset + m.index,
        to: offset + m.index + m[0].length,
        kind: 'style',
        rule: 'RepeatedWords',
        message: 'Did you mean to repeat this word?',
        suggestions: [m[1]],
      });
    }
  }

  if (cfg.preset === 'standard' && !ignored.has('VeryStyle')) {
    for (const m of text.matchAll(/\bvery\s+[a-z]+\b/gi)) {
      if (m.index === undefined) continue;
      out.push({
        from: offset + m.index,
        to: offset + m.index + m[0].length,
        kind: 'style',
        rule: 'VeryStyle',
        message: 'Consider a stronger adjective.',
        suggestions: [],
      });
    }
  }

  return out;
}

function lintBody(body: string): { lints: GrammarLint[]; skippedIndonesian: number } {
  const masked = maskForGrammar(body);
  const paragraphs = splitParagraphs(masked);
  let skippedIndonesian = 0;
  const pending: { offset: number; text: string; hash: string }[] = [];
  const all: GrammarLint[] = [];

  for (const para of paragraphs) {
    if (para.indonesian) {
      skippedIndonesian++;
      continue;
    }
    const cached = cache.get(para.hash);
    if (cached) {
      for (const item of cached) {
        all.push({ ...item, from: para.offset + item.from, to: para.offset + item.to });
      }
    } else {
      pending.push({ offset: para.offset, text: para.text, hash: para.hash });
    }
  }

  if (pending.length > 0) {
    if (mockMode) {
      for (const p of pending) {
        const rel = lintParagraphMock(p.text, 0, currentConfig);
        storeCache(p.hash, rel);
        for (const item of rel) {
          all.push({ ...item, from: p.offset + item.from, to: p.offset + item.to });
        }
      }
    } else if (wasmExp) {
      const reqParas = pending.map((p) => ({ offset: 0, text: p.text }));
      for (let idx = 0; idx < pending.length; idx++) {
        const raw = callWasmJson(wasmExp, 'lint_paragraphs', { paragraphs: [reqParas[idx]] });
        const rel: GrammarLint[] = raw ? (JSON.parse(raw) as GrammarLint[]) : [];
        storeCache(pending[idx].hash, rel);
        for (const item of rel) {
          all.push({ ...item, from: pending[idx].offset + item.from, to: pending[idx].offset + item.to });
        }
      }
    }
  }

  return { lints: dedupeLints(all), skippedIndonesian };
}

function storeCache(hash: string, rel: GrammarLint[]): void {
  if (cache.size >= CACHE_LIMIT) {
    const oldest = cache.keys().next().value;
    if (oldest !== undefined) cache.delete(oldest);
  }
  cache.set(hash, rel);
}

async function initWasm(wasmBase64: string, config: WorkerConfig): Promise<void> {
  if (wasmBase64 === MOCK_HEADER) {
    wasmExp = null;
    mockMode = true;
    currentConfig = config;
    cache.clear();
    self.postMessage({ type: 'ready' } satisfies WorkerResponse);
    return;
  }
  const bytes = decodeBase64(wasmBase64);
  const mod = await WebAssembly.compile(bytes.buffer as ArrayBuffer);
  const imports: WebAssembly.Imports = {};
  for (const imp of WebAssembly.Module.imports(mod)) {
    const ns = (imports[imp.module] ??= {}) as Record<string, WebAssembly.ImportValue>;
    if (imp.name.startsWith('__wbg_getRandomValues')) {
      ns[imp.name] = () => {};
    } else {
      ns[imp.name] = () => 0;
    }
  }
  const inst = await WebAssembly.instantiate(mod, imports);
  wasmExp = inst.exports as unknown as HarperExports;
  mockMode = false;
  configureWasm(config);
  self.postMessage({ type: 'ready' } satisfies WorkerResponse);
}

self.onmessage = (event: MessageEvent<WorkerRequest>) => {
  const msg = event.data;
  if (msg.type === 'init') {
    void initWasm(msg.wasmBase64, msg.config).catch((err: unknown) => {
      self.postMessage({
        type: 'error',
        message: err instanceof Error ? err.message : String(err),
      } satisfies WorkerResponse);
    });
  } else if (msg.type === 'configure') {
    configureWasm(msg.config);
  } else if (msg.type === 'lint') {
    try {
      const { lints, skippedIndonesian } = lintBody(msg.body);
      self.postMessage({
        type: 'lints',
        docId: msg.docId,
        seq: msg.seq,
        body: msg.body,
        lints,
        skippedIndonesian,
      } satisfies WorkerResponse);
    } catch (err: unknown) {
      self.postMessage({
        type: 'error',
        message: err instanceof Error ? err.message : String(err),
      } satisfies WorkerResponse);
    }
  }
};
