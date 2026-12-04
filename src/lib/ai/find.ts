function folded(body: string): { text: string; from: number[]; to: number[] } {
  let text = '';
  const from: number[] = [];
  const to: number[] = [];
  const unit = /\s+|\P{M}\p{M}*|\p{M}+/gsu;
  for (const m of body.matchAll(unit)) {
    const start = m.index!;
    const end = start + m[0].length;
    const out = /^\s/.test(m[0]) ? ' ' : m[0].normalize('NFC');
    for (let i = 0; i < out.length; i++) {
      from.push(start);
      to.push(end);
    }
    text += out;
  }
  return { text, from, to };
}

export function findQuote(body: string, quote: string): { start: number; end: number } | null {
  const q = quote.normalize('NFC').replace(/\s+/g, ' ').trim();
  if (!q) return null;
  const f = folded(body);
  const at = f.text.indexOf(q);
  if (at < 0) return null;
  return { start: f.from[at], end: f.to[at + q.length - 1] };
}
