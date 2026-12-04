import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

const ALLOW = new Set(['Kalem']);
const ALLOW_MARKUP = [/Kal<b>e<\/b>m/g];

const ATTRS = new Set(['title', 'aria-label', 'placeholder', 'alt', 'label']);
const LETTER = /\p{L}/u;
const EMOJI = /(?![©®™])\p{Extended_Pictographic}/gu;

export interface Finding {
  line: number;
  col: number;
  kind: 'text' | 'attr' | 'emoji';
  text: string;
}

const blank = (s: string) => s.replace(/[^\n]/g, ' ');

function skipExpr(src: string, i: number): number {
  let depth = 0;
  for (let j = i; j < src.length; j++) {
    const c = src[j];
    if (c === '"' || c === "'" || c === '`') {
      for (j++; j < src.length && src[j] !== c; j++) {
        if (src[j] === '\\') j++;
        else if (c === '`' && src[j] === '$' && src[j + 1] === '{') j = skipExpr(src, j + 1) - 1;
      }
    } else if (c === '{') depth++;
    else if (c === '}' && --depth === 0) return j + 1;
  }
  return src.length;
}

export function lintSvelte(source: string): Finding[] {
  const out: Finding[] = [];
  const lineCol = (i: number) => {
    const before = source.slice(0, i);
    return { line: before.split('\n').length, col: i - before.lastIndexOf('\n') };
  };
  const push = (i: number, kind: Finding['kind'], text: string) => out.push({ ...lineCol(i), kind, text });

  for (const m of source.matchAll(EMOJI)) push(m.index!, 'emoji', m[0]);

  let src = source
    .replace(/<!--[\s\S]*?-->/g, blank)
    .replace(/<(script|style)\b[^>]*>[\s\S]*?<\/\1>/g, blank);
  for (const re of ALLOW_MARKUP) src = src.replace(re, blank);

  let i = 0;
  let textStart = 0;
  let text = '';
  const flushText = () => {
    const decoded = text.replace(/&[a-z]+;|&#x?[0-9a-f]+;/gi, ' ');
    const trimmed = decoded.trim();
    if (LETTER.test(decoded) && !ALLOW.has(trimmed)) {
      const lead = text.length - text.trimStart().length;
      push(textStart + lead, 'text', trimmed.replace(/\s+/g, ' '));
    }
    text = '';
  };

  while (i < src.length) {
    const c = src[i];
    if (c === '{') {
      flushText();
      i = skipExpr(src, i);
      textStart = i;
    } else if (c === '<' && /[A-Za-z/!]/.test(src[i + 1] ?? '')) {
      flushText();
      i = lintTag(src, i, push);
      textStart = i;
    } else {
      if (!text) textStart = i;
      text += c;
      i++;
    }
  }
  flushText();
  return out.sort((a, b) => a.line - b.line || a.col - b.col);
}

function lintTag(src: string, start: number, push: (i: number, kind: Finding['kind'], text: string) => void): number {
  let i = start + 1;
  while (i < src.length && src[i] !== '>') {
    if (src[i] === '{') {
      i = skipExpr(src, i);
      continue;
    }
    const attr = /^([^\s=>/{}]+)\s*=\s*/.exec(src.slice(i));
    if (!attr) {
      i++;
      continue;
    }
    const name = attr[1];
    i += attr[0].length;
    const q = src[i];
    if (q === '"' || q === "'") {
      let literal = '';
      const valueStart = i + 1;
      for (i++; i < src.length && src[i] !== q; ) {
        if (src[i] === '{') i = skipExpr(src, i);
        else literal += src[i++];
      }
      i++;
      const trimmed = literal.trim();
      if (ATTRS.has(name) && LETTER.test(literal) && !ALLOW.has(trimmed)) push(valueStart, 'attr', `${name}="${trimmed}"`);
    } else if (q === '{') {
      i = skipExpr(src, i);
    } else {
      const bare = /^[^\s>]+/.exec(src.slice(i))?.[0] ?? '';
      if (ATTRS.has(name) && LETTER.test(bare) && !ALLOW.has(bare)) push(i, 'attr', `${name}=${bare}`);
      i += bare.length;
    }
  }
  return i + 1;
}

function svelteFiles(dir: string): string[] {
  const out: string[] = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...svelteFiles(p));
    else if (name.endsWith('.svelte')) out.push(p);
  }
  return out;
}

function lintTree(root: string, log: (line: string) => void = console.log): number {
  let count = 0;
  const files = svelteFiles(join(root, 'src'));
  for (const file of files) {
    for (const f of lintSvelte(readFileSync(file, 'utf8'))) {
      count++;
      const what = f.kind === 'emoji' ? `emoji ${f.text} (U+${f.text.codePointAt(0)!.toString(16).toUpperCase()})` : `${f.kind}: ${f.text}`;
      log(`${relative(root, file)}:${f.line}:${f.col}  ${what}`);
    }
  }
  log(count ? `i18n lint: ${count} finding(s) in ${files.length} .svelte files: use t() (src/lib/i18n)` : `i18n lint: ${files.length} .svelte files clean`);
  return count;
}

if (import.meta.main) process.exit(lintTree(join(import.meta.dir, '..')) ? 1 : 0);
