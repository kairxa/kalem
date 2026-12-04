import type { BinderNode } from './ipc';

const FORBIDDEN = new Set(['<', '>', ':', '"', '/', '\\', '|', '?', '*']);
const RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i;
const CONTROL = /^\p{Cc}$/u;
const SPACE = /^\p{White_Space}$/u;

export function stemFromTitle(title: string): string {
  let out = '';
  let space = false;
  for (const c of title.normalize('NFC')) {
    if (FORBIDDEN.has(c) || (CONTROL.test(c) && !SPACE.test(c))) continue;
    if (SPACE.test(c)) {
      space = out.length > 0;
      continue;
    }
    if (space) {
      out += ' ';
      space = false;
    }
    out += c;
  }
  let stem = [...out.replace(/^\.+/, '')].slice(0, 80).join('');
  while (stem.endsWith('.') || stem.endsWith(' ')) stem = stem.slice(0, -1);
  if (!stem || stem === '_folder') return 'untitled';
  const base = stem.includes('.') ? stem.indexOf('.') : stem.length;
  if (RESERVED.test(stem.slice(0, base))) stem = `${stem.slice(0, base)}_${stem.slice(base)}`;
  return stem;
}

export function fileMatchesTitle(node: Pick<BinderNode, 'path' | 'title' | 'kind'>): boolean {
  const name = node.path.slice(node.path.lastIndexOf('/') + 1);
  return name === stemFromTitle(node.title) + (node.kind === 'doc' ? '.md' : '');
}
