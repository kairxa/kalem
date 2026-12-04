import type { ResearchKind } from '../lib/ipc/types/ResearchKind';
import type { ResearchRefusal } from '../lib/ipc/types/ResearchRefusal';

const RESEARCH_DIR = 'research';
export const MAX_RESEARCH_BYTES = 100 * 1024 * 1024;
export const LARGE_RESEARCH_BYTES = 20 * 1024 * 1024;
export const MAX_IMPORT_PATHS = 50;

export function extOf(name: string): string {
  const base = name.slice(name.lastIndexOf('/') + 1);
  const dot = base.lastIndexOf('.');
  return dot > 0 ? base.slice(dot + 1).toLowerCase() : '';
}

export function stemOf(name: string): string {
  const base = name.slice(name.lastIndexOf('/') + 1);
  const dot = base.lastIndexOf('.');
  return dot > 0 ? base.slice(0, dot) : base;
}

const IMAGE_EXT = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp']);

export function kindOfPath(path: string): ResearchKind {
  const e = extOf(path);
  if (e === 'md' || e === 'markdown') return 'note';
  if (e === 'pdf') return 'pdf';
  return IMAGE_EXT.has(e) ? 'image' : 'other';
}

const collator = new Intl.Collator('en', { numeric: true, sensitivity: 'base' });

export function compareItems(a: { title: string; path: string }, b: { title: string; path: string }): number {
  return collator.compare(a.title, b.title) || (a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
}

function nameStem(source: string, stemFromTitle: (t: string) => string): string {
  const raw = stemOf(source);
  const emptied = raw.normalize('NFC').replace(/[<>:"/\\|?*\p{Cc}\s.]/gu, '') === '';
  return emptied ? 'file' : stemFromTitle(raw);
}

export function researchName(source: string, existing: string[], stemFromTitle: (t: string) => string): string {
  let ext = extOf(source);
  if (ext === 'txt') ext = 'md';
  const stem = nameStem(source, stemFromTitle);
  const taken = new Set(existing.map((p) => p.toLowerCase()));
  const make = (s: string) => `${RESEARCH_DIR}/${s}${ext ? `.${ext}` : ''}`;
  let path = make(stem);
  for (let i = 2; taken.has(path.toLowerCase()); i++) path = make(`${stem}-${i}`);
  return path;
}

const ascii = (b: Uint8Array, at: number, s: string) => s.split('').every((c, i) => b[at + i] === c.charCodeAt(0));

function isImage(b: Uint8Array): boolean {
  return (
    (b.length >= 8 && b[0] === 0x89 && ascii(b, 1, 'PNG')) ||
    (b.length >= 3 && b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) ||
    (b.length >= 6 && ascii(b, 0, 'GIF8')) ||
    (b.length >= 12 && ascii(b, 0, 'RIFF') && ascii(b, 8, 'WEBP'))
  );
}

export function utf8Text(b: Uint8Array): string | null {
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(b).replace(/^﻿/, '');
  } catch {
    return null;
  }
}

export function refusal(name: string, bytes: Uint8Array, size = bytes.length): ResearchRefusal | null {
  if (size === 0) return 'empty';
  if (size > MAX_RESEARCH_BYTES) return 'too_large';
  const e = extOf(name);
  if (e === 'pdf') return ascii(bytes, 0, '%PDF-') ? null : 'unreadable';
  if (IMAGE_EXT.has(e)) return isImage(bytes) ? null : 'unreadable';
  if (e === 'md' || e === 'markdown' || e === 'txt') return utf8Text(bytes) === null ? 'unreadable' : null;
  return 'unsupported';
}

export function adoptId(text: string, id: string, title: string, plainScalar: (s: string) => string): string {
  const m = /^---\r?\n([\s\S]*?)\r?\n---(\r?\n|$)/.exec(text);
  if (!m) {
    const eol = text.includes('\r\n') ? '\r\n' : '\n';
    return `---${eol}id: ${id}${eol}title: ${plainScalar(title)}${eol}---${eol}${text}`;
  }
  if (/^id:\s*\S/m.test(m[1])) return text;
  const eol = text.includes('\r\n') ? '\r\n' : '\n';
  return `---${eol}id: ${id}${eol}${m[1]}${eol}---${m[2]}${text.slice(m[0].length)}`;
}

export function stubBytes(name: string, _size?: number): string {
  const e = extOf(name);
  const head: Record<string, number[]> = {
    pdf: [...'%PDF-1.4\n'].map((c) => c.charCodeAt(0)),
    png: [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1],
    jpg: [0xff, 0xd8, 0xff, 0xe0],
    jpeg: [0xff, 0xd8, 0xff, 0xe0],
    gif: [...'GIF89a'].map((c) => c.charCodeAt(0)),
    webp: [...'RIFF\0\0\0\0WEBP'].map((c) => c.charCodeAt(0)),
  };
  const bytes = new Uint8Array(head[e] ?? [0x50, 0x4b, 0x03, 0x04]);
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s);
}
