import type { ClipFailure } from '../lib/ipc/types/ClipFailure';

export interface MockWebPage {
  failure?: ClipFailure;
  detail?: string | null;
  type?: string;
  title?: string;
  markdown?: string;
  byline?: string;
  site?: string;
  finalUrl?: string;
  b64?: string;
  images?: { src: string; b64: string | null }[];
}

export interface ClipUrl {
  url: string;
  host: string;
}

export function clipUrl(raw: string): ClipUrl | null {
  const t = raw.trim();
  if (!/^https?:\/\//i.test(t)) return null;
  let u: URL;
  try {
    u = new URL(t);
  } catch {
    return null;
  }
  if (!u.hostname || u.username || u.password) return null;
  u.hash = '';
  return { url: u.href, host: u.hostname };
}

export function clipTitle(raw: string): string {
  return [...raw.replace(/\s+/g, ' ').trim()].slice(0, 200).join('');
}

const EXT: Record<string, string> = {
  'application/pdf': 'pdf',
  'image/png': 'png',
  'image/jpeg': 'jpg',
  'image/gif': 'gif',
  'image/webp': 'webp',
  'text/plain': 'md',
};

export function clipExt(type: string): string | null {
  return EXT[type] ?? null;
}

export function clipFileName(url: string, type: string): string {
  let seg = '';
  try {
    seg = decodeURIComponent(new URL(url).pathname.split('/').filter(Boolean).pop() ?? '');
  } catch {
    seg = '';
  }
  const stem = seg.replace(/\.[A-Za-z0-9]{1,5}$/, '') || 'download';
  return `${stem}.${EXT[type] ?? 'bin'}`;
}
