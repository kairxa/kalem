import { scanDialect } from '../editor/dialect/scan';
import type { CriticSpan } from '../editor/dialect/types';

function maskedRanges(spans: readonly CriticSpan[]): [number, number][] {
  const out: [number, number][] = [];
  for (const s of spans) {
    if (s.kind === 'comment' || s.kind === 'delete') out.push([s.innerFrom, s.innerTo]);
    else if (s.kind === 'substitute' && s.arrow !== undefined) out.push([s.innerFrom, s.arrow]);
  }
  return out;
}

export function maskCritic(text: string): string {
  if (!text.includes('{')) return text;
  const ranges = maskedRanges(scanDialect(text).critic);
  if (!ranges.length) return text;
  let out = '';
  let at = 0;
  for (const [from, to] of ranges) {
    out += text.slice(at, from) + text.slice(from, to).replace(/[^\r\n]/g, ' ');
    at = to;
  }
  return out + text.slice(at);
}
