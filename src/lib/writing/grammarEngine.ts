import { compileIdRules, lintIndonesianParagraph, type CompiledIdRules, type IdGrammarRules } from './idGrammar';
import { crossesRubyBoundary, isValidFuriganaPart, MAX_BASE_CHARS, projectBaseOnly } from '../editor/dialect/furigana';
import { dedupeLints, looksEnglish, maskForGrammar, splitParagraphs, type GrammarLint } from './text';

export interface WorkerConfig {
  dialect: 'american' | 'british' | 'canadian' | 'australian';
  preset: 'fiction' | 'standard';
  customWords: string[];
  ignoredRules: string[];
}

export interface HarperExports {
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

function startsWithOpeningQuote(text: string): boolean {
  const trimmed = text.trimStart();
  return trimmed.startsWith('"') || trimmed.startsWith('“');
}

interface PendingParagraph {
  offset: number;
  text: string;
  key: string;
}

function paragraphOf(pending: readonly PendingParagraph[], pos: number): number {
  let lo = 0;
  let hi = pending.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (pending[mid].offset <= pos) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

export class GrammarEngine {
  #wasm: HarperExports | null = null;
  #mock = false;
  #idRules: CompiledIdRules | null = null;
  #config: WorkerConfig = { dialect: 'american', preset: 'fiction', customWords: [], ignoredRules: [] };
  #customWords = new Set<string>();
  #ignoredRules = new Set<string>();
  #cache = new Map<string, GrammarLint[]>();

  async init(wasmBase64: string | null, idGrammarJson: string | null, config: WorkerConfig): Promise<void> {
    this.#idRules = idGrammarJson ? compileIdRules(JSON.parse(idGrammarJson) as IdGrammarRules) : null;
    if (!wasmBase64) {
      this.#use(null, false, config);
      return;
    }
    if (wasmBase64 === MOCK_HEADER) {
      this.#use(null, true, config);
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
    this.#use(inst.exports as unknown as HarperExports, false, config);
  }

  useWasm(exp: HarperExports, config: WorkerConfig): void {
    this.#use(exp, false, config);
  }

  #use(exp: HarperExports | null, mock: boolean, config: WorkerConfig): void {
    this.#wasm = exp;
    this.#mock = mock;
    this.configure(config);
  }

  configure(cfg: WorkerConfig): void {
    this.#config = cfg;
    this.#customWords = new Set(cfg.customWords.map((w) => w.toLowerCase()));
    this.#ignoredRules = new Set(cfg.ignoredRules);
    this.#cache.clear();
    if (!this.#wasm) return;
    callWasmJson(this.#wasm, 'configure', {
      dialect: cfg.dialect,
      preset: cfg.preset,
      custom_words: cfg.customWords,
      ignored_rules: cfg.ignoredRules,
    });
  }

  #sceneIsIndonesian(paragraphs: readonly ReturnType<typeof splitParagraphs>[number][], english: readonly boolean[]): boolean {
    let idParas = 0;
    let enParas = 0;
    for (let i = 0; i < paragraphs.length; i++) {
      if (paragraphs[i].indonesian) idParas++;
      else if (english[i]) enParas++;
    }
    return idParas > 0 && idParas >= enParas;
  }

  #lintIndonesianCached(
    para: ReturnType<typeof splitParagraphs>[number],
    nextOpensQuote: boolean,
    idRules: CompiledIdRules,
  ): GrammarLint[] {
    const key = `id:${nextOpensQuote ? '1' : '0'}:${para.hash}`;
    let rel = this.#cache.get(key);
    if (!rel) {
      rel = lintIndonesianParagraph(para.text, 0, idRules, {
        preset: this.#config.preset,
        customWords: this.#customWords,
        ignoredRules: this.#ignoredRules,
        nextParagraphOpensQuote: nextOpensQuote,
      });
      this.#store(key, rel);
    }
    return rel;
  }

  #placeLints(
    all: GrammarLint[],
    rel: readonly GrammarLint[],
    offset: number,
    proj: ReturnType<typeof projectBaseOnly> | null,
    origBody: string,
  ): void {
    for (const item of rel) {
      const pFrom = offset + item.from;
      const pTo = offset + item.to;
      if (proj && pTo > pFrom && pTo <= proj.origEnd.length) {
        if (crossesRubyBoundary(proj, pFrom, pTo)) continue;
        const origFrom = proj.origStart[pFrom];
        const origTo = proj.origEnd[pTo - 1];
        const spanIdx = proj.rubySpanOf[pFrom];
        let suggestions = item.suggestions;
        if (spanIdx !== null && spanIdx !== undefined) {
          const sp = proj.spans[spanIdx];
          const prefix = origBody.slice(sp.baseFrom, origFrom);
          const suffix = origBody.slice(origTo, sp.baseTo);
          suggestions = suggestions.filter((s) => isValidFuriganaPart(prefix + s + suffix, MAX_BASE_CHARS));
        }
        all.push({ ...item, from: origFrom, to: origTo, suggestions });
      } else {
        all.push({ ...item, from: pFrom, to: pTo });
      }
    }
  }

  #routeToIndonesian(para: { indonesian: boolean }, hasIdRules: boolean, enEnabled: boolean, sceneIsId: boolean, isEng: boolean): boolean {
    return para.indonesian || (hasIdRules && (!enEnabled || (sceneIsId && !isEng)));
  }

  lintBody(body: string): { lints: GrammarLint[]; skippedIndonesian: number } {
    const masked = maskForGrammar(body);
    const proj = masked.includes('{') && masked.includes('|') ? projectBaseOnly(masked) : null;
    const paragraphs = splitParagraphs(proj ? proj.text : masked);
    let skippedIndonesian = 0;
    const enEnabled = this.#mock || this.#wasm !== null;
    const pendingEn: PendingParagraph[] = [];
    const all: GrammarLint[] = [];

    const english = paragraphs.map((para) => !para.indonesian && looksEnglish(para.text));
    const sceneIsIndonesian = this.#sceneIsIndonesian(paragraphs, english);
    const idRules = this.#idRules;

    for (let i = 0; i < paragraphs.length; i++) {
      const para = paragraphs[i];
      const nextOpensQuote = i + 1 < paragraphs.length && startsWithOpeningQuote(paragraphs[i + 1].text);
      if (this.#routeToIndonesian(para, idRules !== null, enEnabled, sceneIsIndonesian, english[i])) {
        if (idRules) this.#placeLints(all, this.#lintIndonesianCached(para, nextOpensQuote, idRules), para.offset, proj, masked);
        else if (enEnabled) skippedIndonesian++;
        continue;
      }
      if (!enEnabled) continue;
      const key = `en:${para.hash}`;
      const cached = this.#cache.get(key);
      if (cached) this.#placeLints(all, cached, para.offset, proj, masked);
      else pendingEn.push({ offset: para.offset, text: para.text, key });
    }

    if (pendingEn.length > 0) {
      const rels = this.#lintEnglish(pendingEn);
      for (let i = 0; i < pendingEn.length; i++) {
        this.#store(pendingEn[i].key, rels[i]);
        this.#placeLints(all, rels[i], pendingEn[i].offset, proj, masked);
      }
    }

    return { lints: dedupeLints(all), skippedIndonesian };
  }

  #lintEnglish(pending: readonly PendingParagraph[]): GrammarLint[][] {
    if (this.#mock) return pending.map((p) => lintParagraphMock(p.text, 0, this.#config));
    const rels: GrammarLint[][] = pending.map(() => []);
    if (!this.#wasm) return rels;
    const raw = callWasmJson(this.#wasm, 'lint_paragraphs', {
      paragraphs: pending.map((p) => ({ offset: p.offset, text: p.text })),
    });
    if (!raw) return rels;
    for (const item of JSON.parse(raw) as GrammarLint[]) {
      const i = paragraphOf(pending, item.from);
      const p = pending[i];
      if (item.from < p.offset || item.to > p.offset + p.text.length) continue;
      rels[i].push({ ...item, from: item.from - p.offset, to: item.to - p.offset });
    }
    return rels;
  }

  #store(key: string, rel: GrammarLint[]): void {
    if (this.#cache.size >= CACHE_LIMIT) {
      const oldest = this.#cache.keys().next().value;
      if (oldest !== undefined) this.#cache.delete(oldest);
    }
    this.#cache.set(key, rel);
  }
}
