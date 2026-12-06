import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it, vi } from 'vitest';
import { GrammarEngine, type HarperExports, type WorkerConfig } from './grammarEngine';
import { maskForGrammar } from './text';

const CONFIG: WorkerConfig = { dialect: 'american', preset: 'fiction', customWords: [], ignoredRules: [] };

interface Para {
  offset: number;
  text: string;
}

function fakeHarper() {
  const memory = new WebAssembly.Memory({ initial: 4, maximum: 64 });
  const decoder = new TextDecoder();
  const encoder = new TextEncoder();
  let top = 8;
  let result = { ptr: 0, len: 0 };
  const requests: Para[][] = [];
  const grow = (need: number) => {
    const missing = need - memory.buffer.byteLength;
    if (missing > 0) memory.grow(Math.ceil(missing / 65536));
  };
  const alloc = (len: number) => {
    grow(top + len);
    const ptr = top;
    top += len;
    return ptr;
  };
  const exp: HarperExports = {
    memory,
    alloc,
    dealloc: () => {},
    result_ptr: () => result.ptr,
    result_len: () => result.len,
    configure: () => 0,
    lint_paragraphs: (ptr, len) => {
      const req = JSON.parse(decoder.decode(new Uint8Array(memory.buffer, ptr, len))) as { paragraphs: Para[] };
      requests.push(req.paragraphs);
      const out = [];
      for (const p of req.paragraphs) {
        for (const m of p.text.matchAll(/\bteh\b/g)) {
          out.push({ from: p.offset + m.index, to: p.offset + m.index + 3, kind: 'spelling', rule: 'SpellCheck', message: 'Typo', suggestions: ['the'] });
        }
      }
      const bytes = encoder.encode(JSON.stringify(out));
      const at = alloc(bytes.length);
      new Uint8Array(memory.buffer, at, bytes.length).set(bytes);
      result = { ptr: at, len: bytes.length };
      return 0;
    },
  };
  return { exp, requests };
}

describe('GrammarEngine: English through the WASM pack', () => {
  it('lints every new paragraph in one WASM call and maps lints back to their paragraphs', () => {
    const { exp, requests } = fakeHarper();
    const engine = new GrammarEngine();
    engine.useWasm(exp, CONFIG);
    const body = 'She saw teh ferry and the lanterns.\n\nThe night was long and teh water was dark.\n\nIt was the end of teh day for them.';
    const { lints } = engine.lintBody(body);

    expect(requests).toHaveLength(1);
    expect(requests[0]).toHaveLength(3);
    expect(requests[0].map((p) => body.slice(p.offset, p.offset + p.text.length))).toEqual(requests[0].map((p) => p.text));
    expect(lints.map((l) => body.slice(l.from, l.to))).toEqual(['teh', 'teh', 'teh']);
    expect(lints.map((l) => l.from)).toEqual([...body.matchAll(/teh/g)].map((m) => m.index));
  });

  it('only sends paragraphs that changed; cached ones keep their place', () => {
    const { exp, requests } = fakeHarper();
    const engine = new GrammarEngine();
    engine.useWasm(exp, CONFIG);
    const one = 'She saw teh ferry and the lanterns.';
    const two = 'The night was long and teh water was dark.';
    engine.lintBody(`${one}\n\n${two}`);
    const body = `It was the start of the day for them.\n\n${one}\n\n${two}`;
    const { lints } = engine.lintBody(body);

    expect(requests).toHaveLength(2);
    expect(requests[1].map((p) => p.text)).toEqual(['It was the start of the day for them.']);
    expect(lints.map((l) => body.slice(l.from, l.to))).toEqual(['teh', 'teh']);
  });

  it('asks each non-Indonesian paragraph whether it looks English once, even in a mostly Indonesian scene', async () => {
    const text = await import('./text');
    const spy = vi.spyOn(text, 'looksEnglish');
    const { exp, requests } = fakeHarper();
    const engine = new GrammarEngine();
    const idRules = readFileSync(resolve(process.cwd(), 'tools/packs/id-grammar-rules.json'), 'utf8');
    await engine.init(null, idRules, CONFIG);
    engine.useWasm(exp, CONFIG);
    engine.lintBody([
      'Dia melihat kapal itu dari jauh dan tidak bisa bicara.',
      'Mereka sudah pulang ke rumah saat malam tiba.',
      'She saw teh ferry and the lanterns.',
      'Lampu kapal menyala terang.',
    ].join('\n\n'));
    expect(spy.mock.calls.map((c) => c[0])).toEqual(['She saw teh ferry and the lanterns.', 'Lampu kapal menyala terang.']);
    expect(requests).toEqual([[{ offset: expect.any(Number), text: 'She saw teh ferry and the lanterns.' }]]);
  });
});

function legacyMask(body: string): string {
  const chars = body.split('');
  const len = body.length;
  const blankSpan = (from: number, to: number) => {
    const end = Math.min(to, chars.length);
    for (let i = Math.max(0, from); i < end; i++) if (chars[i] !== '\n' && chars[i] !== '\r') chars[i] = ' ';
  };
  let pos = 0;
  let fenceChar = '';
  let fenceLen = 0;
  for (const raw of body.split('\n')) {
    const lineStart = pos;
    const lineEnd = pos + raw.length;
    pos = lineEnd + 1;
    const trimmed = raw.trimStart();
    const fenceMatch = /^(`{3,}|~{3,})/.exec(trimmed);
    if (fenceChar) {
      blankSpan(lineStart, lineEnd);
      if (fenceMatch && fenceMatch[1][0] === fenceChar && fenceMatch[1].length >= fenceLen && trimmed.slice(fenceMatch[1].length).trim() === '') {
        fenceChar = '';
        fenceLen = 0;
      }
      continue;
    }
    if (fenceMatch) {
      fenceChar = fenceMatch[1][0];
      fenceLen = fenceMatch[1].length;
      blankSpan(lineStart, lineEnd);
      continue;
    }
    if (/^\[\^[^\]]+\]:/.test(trimmed)) blankSpan(lineStart, lineEnd);
  }
  let masked = chars.join('');
  const blankRegex = (re: RegExp) => {
    for (const m of masked.matchAll(re)) blankSpan(m.index, m.index + m[0].length);
    masked = chars.join('');
  };
  blankRegex(/<!--[\s\S]*?-->/g);
  blankRegex(/`[^`\n]+`/g);
  blankRegex(/\{>>[^\n]*?<<\}/g);
  blankRegex(/\{--[^\n]*?--\}/g);
  for (const m of masked.matchAll(/\{~~([^\n]*?)~>([^\n]*?)~~\}/g)) {
    blankSpan(m.index, m.index + 3 + m[1].length + 2);
    blankSpan(m.index + m[0].length - 3, m.index + m[0].length);
  }
  masked = chars.join('');
  for (const m of masked.matchAll(/(\{\+\+|\+\+\}|\{==|==\})/g)) blankSpan(m.index, m.index + m[0].length);
  masked = chars.join('');
  blankRegex(/!\[[^\]]*\]\([^)]*\)/g);
  for (const m of masked.matchAll(/\[([^\]]+)\]\(([^)]*)\)/g)) {
    chars[m.index] = ' ';
    blankSpan(m.index + 1 + m[1].length, m.index + m[0].length);
  }
  masked = chars.join('');
  blankRegex(/\[\^[^\]]+\]/g);
  blankRegex(/https?:\/\/\S+/g);
  const out = chars.join('');
  return out.length === len ? out : body;
}

const PIECES = [
  'the ferry', ' ', 'was late', '.', '\n', '\n\n', '\r\n', '`code`', '`', '```', '~~~', '```js\n', '<!--', '-->',
  '<!-- note -->', '{>>c<<}', '{>>', '<<}', '{--gone--}', '{~~old~>new~~}', '{~~', '~>', '~~}', '{++add++}', '{==hi==}',
  '[link](http://a.b)', '![img](p.png)', '[', ']', '(', ')', '[^1]', '[^1]: note', 'https://kalem.ink/x', '駅の', '🙂',
  '  ', '\t', 'Lantern', 'teh', '==', '++}',
];

function corpus(seed: number, n: number): string {
  let s = seed >>> 0;
  const rand = () => {
    s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
    return s / 2 ** 32;
  };
  let out = '';
  for (let i = 0; i < n; i++) out += PIECES[Math.floor(rand() * PIECES.length)];
  return out;
}

function longScene(words: number): string {
  const vocab = ['the', 'ferry', 'was', 'late', 'and', 'she', 'watched', 'lanterns', 'on', 'water', 'teh', '駅の'];
  const paras: string[] = [];
  for (let n = 0; n < words; n += 80) {
    const p: string[] = [];
    for (let i = 0; i < 80; i++) p.push(vocab[(n + i * 7) % vocab.length]);
    const extra = n % 400 === 0 ? ' {>>note<<} `code` [link](https://x.y) {~~a~>b~~} <!-- c --> [^2]' : '';
    paras.push(`${p.join(' ')}${extra}.`);
  }
  return `${paras.join('\n\n')}\n\n\`\`\`\nfenced\n\`\`\`\n\n[^2]: a footnote\n`;
}

describe('maskForGrammar', () => {
  it('matches the reference masking on random markup-heavy text', () => {
    for (let seed = 1; seed <= 400; seed++) {
      const body = corpus(seed, 60);
      expect(maskForGrammar(body), `seed ${seed}`).toBe(legacyMask(body));
    }
  });

  it('masks a 20,000-word scene with the same output, without rebuilding it from a char array', () => {
    const body = longScene(20_000);
    const expected = legacyMask(body);
    const join = vi.spyOn(Array.prototype, 'join');
    const start = performance.now();
    const masked = maskForGrammar(body);
    const ms = performance.now() - start;
    const joins = join.mock.calls.length;
    join.mockRestore();
    expect(masked).toBe(expected);
    expect(masked.length).toBe(body.length);
    expect(joins).toBe(0);
    expect(ms).toBeLessThan(250);
  });
});
