export class YamlError extends Error {}

type Value = null | boolean | number | string | Value[] | { [k: string]: Value };

interface Line {
  indent: number;
  text: string;
  no: number;
}

export function parseYaml(text: string): Value {
  const lines = toLines(text);
  if (!lines.length) return null;
  const p = new Block(lines);
  const v = p.node(lines[0].indent);
  if (p.i < lines.length) throw new YamlError(`line ${lines[p.i].no}: unexpected indentation`);
  return v;
}

function stripComment(s: string): string {
  let q: string | null = null;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (q) {
      if (c === '\\' && q === '"') i++;
      else if (c === q) q = null;
    } else if (c === '"' || c === "'") {
      if (i === 0 || /[\s[{,:-]/.test(s[i - 1])) q = c;
    } else if (c === '#' && (i === 0 || /\s/.test(s[i - 1]))) return s.slice(0, i);
  }
  return s;
}

function toLines(text: string): Line[] {
  const out: Line[] = [];
  text.replace(/\r/g, '').split('\n').forEach((raw, i) => {
    if (raw.includes('\t') && /^\s*\t/.test(raw)) throw new YamlError(`line ${i + 1}: tab indentation`);
    const body = stripComment(raw).replace(/\s+$/, '');
    if (!body.trim() || body === '---' || body === '...') return;
    out.push({ indent: body.length - body.trimStart().length, text: body.trimStart(), no: i + 1 });
  });
  return out;
}

const isSeqItem = (t: string) => t === '-' || t.startsWith('- ');

class Block {
  i = 0;
  constructor(private lines: Line[]) {}

  node(indent: number): Value {
    const l = this.lines[this.i];
    if (!l || l.indent < indent) return null;
    if (isSeqItem(l.text)) return this.seq(l.indent);
    if (keySplit(l.text)) return this.map(l.indent);
    this.i++;
    return this.inline(l, l.text);
  }

  private seq(indent: number): Value[] {
    const out: Value[] = [];
    for (let l = this.lines[this.i]; l && l.indent === indent && isSeqItem(l.text); l = this.lines[this.i]) {
      const rest = l.text.slice(1).trimStart();
      if (!rest) {
        this.i++;
        out.push(this.child(indent));
      } else if (isSeqItem(rest) || (keySplit(rest) && !/^[[{"']/.test(rest))) {
        const at = indent + (l.text.length - rest.length);
        this.lines[this.i] = { indent: at, text: rest, no: l.no };
        out.push(isSeqItem(rest) ? this.seq(at) : this.map(at));
      } else {
        this.i++;
        out.push(this.inline(l, rest));
      }
    }
    return out;
  }

  private map(indent: number): { [k: string]: Value } {
    const out: { [k: string]: Value } = {};
    for (let l = this.lines[this.i]; l && l.indent === indent && !isSeqItem(l.text); l = this.lines[this.i]) {
      const kv = keySplit(l.text);
      if (!kv) throw new YamlError(`line ${l.no}: expected "key: value"`);
      this.i++;
      const [key, rest] = kv;
      if (rest) out[key] = this.inline(l, rest);
      else {
        const next = this.lines[this.i];
        out[key] = next && next.indent === indent && isSeqItem(next.text) ? this.seq(indent) : this.child(indent);
      }
    }
    return out;
  }

  private child(indent: number): Value {
    const next = this.lines[this.i];
    return next && next.indent > indent ? this.node(next.indent) : null;
  }

  private inline(l: Line, text: string): Value {
    if (/^[|>]/.test(text)) throw new YamlError(`line ${l.no}: block scalars are not supported`);
    if (/^[&*!]/.test(text)) throw new YamlError(`line ${l.no}: anchors and tags are not supported`);
    let src = text;
    if (/^[[{]/.test(src)) {
      while (!balanced(src) && this.i < this.lines.length) src += ' ' + this.lines[this.i++].text;
    }
    const f = new Flow(src, l.no);
    const v = f.value(false);
    f.end();
    return v;
  }
}

function keySplit(t: string): [string, string] | null {
  if (/^[[{]/.test(t)) return null;
  if (t[0] === '"' || t[0] === "'") {
    const f = new Flow(t, 0);
    let key: Value;
    try {
      key = f.quoted();
    } catch {
      return null;
    }
    const rest = t.slice(f.pos);
    const m = /^\s*:(\s+|$)/.exec(rest);
    return m ? [String(key), rest.slice(m[0].length).trim()] : null;
  }
  const m = /^([^#]*?):(\s+|$)/.exec(t);
  return m ? [m[1].trim(), t.slice(m[0].length).trim()] : null;
}

function balanced(s: string): boolean {
  let depth = 0;
  let q: string | null = null;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (q) {
      if (c === '\\' && q === '"') i++;
      else if (c === q) q = null;
    } else if (c === '"' || c === "'") {
      if (i === 0 || /[\s[{,:]/.test(s[i - 1])) q = c;
    } else if (c === '[' || c === '{') depth++;
    else if (c === ']' || c === '}') depth--;
  }
  return depth <= 0;
}

class Flow {
  pos = 0;
  constructor(
    private s: string,
    private no: number,
  ) {}

  private fail(msg: string): never {
    throw new YamlError(`line ${this.no}: ${msg} in ${JSON.stringify(this.s)}`);
  }

  private ws(): void {
    while (this.pos < this.s.length && /\s/.test(this.s[this.pos])) this.pos++;
  }

  end(): void {
    this.ws();
    if (this.pos < this.s.length) this.fail('unexpected text');
  }

  value(inFlow: boolean): Value {
    this.ws();
    const c = this.s[this.pos];
    if (c === '{') return this.map();
    if (c === '[') return this.seq();
    if (c === '"' || c === "'") return this.quoted();
    return resolve(this.plain(inFlow, false));
  }

  quoted(): string {
    const q = this.s[this.pos++];
    let out = '';
    for (;;) {
      if (this.pos >= this.s.length) this.fail('unclosed quote');
      const c = this.s[this.pos++];
      if (q === "'") {
        if (c === "'") {
          if (this.s[this.pos] === "'") {
            out += "'";
            this.pos++;
          } else return out;
        } else out += c;
      } else if (c === '"') return out;
      else if (c === '\\') {
        const e = this.s[this.pos++];
        const simple: Record<string, string> = { n: '\n', t: '\t', r: '\r', '"': '"', '\\': '\\', '/': '/', '0': '\0', ' ': ' ' };
        if (e in simple) out += simple[e];
        else if (e === 'u' || e === 'x' || e === 'U') {
          const len = e === 'x' ? 2 : e === 'u' ? 4 : 8;
          const hex = this.s.slice(this.pos, this.pos + len);
          if (!/^[0-9a-fA-F]+$/.test(hex) || hex.length !== len) this.fail('bad escape');
          out += String.fromCodePoint(parseInt(hex, 16));
          this.pos += len;
        } else this.fail(`bad escape \\${e}`);
      } else out += c;
    }
  }

  private plain(inFlow: boolean, key: boolean): string {
    const start = this.pos;
    while (this.pos < this.s.length) {
      const c = this.s[this.pos];
      const next = this.s[this.pos + 1];
      if (inFlow && (c === ',' || c === ']' || c === '}')) break;
      if (key && c === ':' && (next === undefined || /[\s,\]}]/.test(next))) break;
      if (inFlow && c === ':' && (next === undefined || /\s/.test(next)) && !key) this.fail('unexpected ":"');
      this.pos++;
    }
    return this.s.slice(start, this.pos).trim();
  }

  private map(): { [k: string]: Value } {
    this.pos++;
    const out: { [k: string]: Value } = {};
    for (;;) {
      this.ws();
      if (this.s[this.pos] === '}') {
        this.pos++;
        return out;
      }
      const c = this.s[this.pos];
      const key = c === '"' || c === "'" ? this.quoted() : this.plain(true, true);
      if (!key && c !== '"' && c !== "'") this.fail('empty key');
      this.ws();
      if (this.s[this.pos] === ':') {
        this.pos++;
        out[key] = this.value(true);
      } else out[key] = null;
      this.ws();
      if (this.s[this.pos] === ',') this.pos++;
      else if (this.s[this.pos] !== '}') this.fail('expected "," or "}"');
    }
  }

  private seq(): Value[] {
    this.pos++;
    const out: Value[] = [];
    for (;;) {
      this.ws();
      if (this.s[this.pos] === ']') {
        this.pos++;
        return out;
      }
      out.push(this.value(true));
      this.ws();
      if (this.s[this.pos] === ',') this.pos++;
      else if (this.s[this.pos] !== ']') this.fail('expected "," or "]"');
    }
  }
}

function resolve(s: string): Value {
  if (/^(null|Null|NULL|~)?$/.test(s)) return null;
  if (/^(true|True|TRUE)$/.test(s)) return true;
  if (/^(false|False|FALSE)$/.test(s)) return false;
  if (/^[-+]?[0-9]+$/.test(s)) return Number(s);
  if (/^0x[0-9a-fA-F]+$/.test(s)) return parseInt(s.slice(2), 16);
  if (/^0o[0-7]+$/.test(s)) return parseInt(s.slice(2), 8);
  if (/^[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?$/.test(s)) return Number(s);
  if (/^[-+]?\.(inf|Inf|INF)$/.test(s)) return s.startsWith('-') ? -Infinity : Infinity;
  if (/^\.(nan|NaN|NAN)$/.test(s)) return NaN;
  return s;
}

export function scalar(s: string): string {
  const plain = /^[A-Za-z0-9][A-Za-z0-9 _.-]*$/.test(s) && !/ $/.test(s) && resolve(s) === s;
  return plain ? s : JSON.stringify(s);
}

export function flow(v: unknown): string {
  if (v === null || v === undefined) return 'null';
  if (typeof v === 'string') return scalar(v);
  if (typeof v === 'number' || typeof v === 'boolean') return String(v);
  if (Array.isArray(v)) return `[${v.map(flow).join(', ')}]`;
  const entries = Object.entries(v as Record<string, unknown>);
  return entries.length ? `{ ${entries.map(([k, x]) => `${scalar(k)}: ${flow(x)}`).join(', ')} }` : '{}';
}
