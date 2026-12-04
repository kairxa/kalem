import { resolveAsset, type RefusalCode } from '../lib/assets';

type SniffFormat = 'png' | 'jpeg' | 'gif' | 'webp' | 'bmp' | 'tiff';

export interface Sniffed {
  format: SniffFormat;
  width: number;
  height: number;
}

export interface MockAsset {
  b64: string;
  mime: string;
  width: number;
  height: number;
  bytes: number;
  ext: string;
}

export const MAX_ASSET_BYTES = 50 * 1024 * 1024;
const KEEP_MAX_BYTES = 10 * 1024 * 1024;
const KEEP_MAX_EDGE = 4096;
const CONVERT_EDGE = 3200;

const ascii = (b: Uint8Array, at: number, s: string) => s.split('').every((c, i) => b[at + i] === c.charCodeAt(0));
const u16be = (b: Uint8Array, at: number) => (b[at] << 8) | b[at + 1];
const u32be = (b: Uint8Array, at: number) => ((b[at] << 24) | (b[at + 1] << 16) | (b[at + 2] << 8) | b[at + 3]) >>> 0;
const u16le = (b: Uint8Array, at: number) => b[at] | (b[at + 1] << 8);
const u24le = (b: Uint8Array, at: number) => b[at] | (b[at + 1] << 8) | (b[at + 2] << 16);
const u32le = (b: Uint8Array, at: number) => (b[at] | (b[at + 1] << 8) | (b[at + 2] << 16) | (b[at + 3] << 24)) >>> 0;

export function jpegSof(b: Uint8Array): number {
  let i = 2;
  while (i + 9 < b.length) {
    if (b[i] !== 0xff) return -1;
    const m = b[i + 1];
    if (m === 0xd8 || m === 0x01 || (m >= 0xd0 && m <= 0xd7) || m === 0xff) {
      i += m === 0xff ? 1 : 2;
      continue;
    }
    if (m === 0xc0 || m === 0xc1 || m === 0xc2) return i + 5;
    if (m === 0xda) return -1;
    i += 2 + u16be(b, i + 2);
  }
  return -1;
}

function tiffSize(b: Uint8Array): { width: number; height: number } {
  const le = b[0] === 0x49;
  const r16 = (at: number) => (le ? u16le(b, at) : u16be(b, at));
  const r32 = (at: number) => (le ? u32le(b, at) : u32be(b, at));
  const ifd = r32(4);
  let width = 0;
  let height = 0;
  if (ifd + 2 > b.length) return { width, height };
  const n = r16(ifd);
  for (let i = 0; i < n && ifd + 2 + i * 12 + 12 <= b.length; i++) {
    const e = ifd + 2 + i * 12;
    const tag = r16(e);
    const val = r16(e + 2) === 3 ? r16(e + 8) : r32(e + 8);
    if (tag === 256) width = val;
    if (tag === 257) height = val;
  }
  return { width, height };
}

export function sniff(b: Uint8Array): Sniffed | null {
  if (b.length >= 24 && b[0] === 0x89 && ascii(b, 1, 'PNG\r\n') && b[6] === 0x1a && b[7] === 0x0a) {
    return { format: 'png', width: u32be(b, 16), height: u32be(b, 20) };
  }
  if (b.length > 4 && b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) {
    const at = jpegSof(b);
    return at < 0 ? null : { format: 'jpeg', height: u16be(b, at), width: u16be(b, at + 2) };
  }
  if (b.length >= 10 && ascii(b, 0, 'GIF8')) return { format: 'gif', width: u16le(b, 6), height: u16le(b, 8) };
  if (b.length >= 30 && ascii(b, 0, 'RIFF') && ascii(b, 8, 'WEBP')) {
    if (ascii(b, 12, 'VP8X')) return { format: 'webp', width: u24le(b, 24) + 1, height: u24le(b, 27) + 1 };
    if (ascii(b, 12, 'VP8L') && b[20] === 0x2f) {
      const bits = u32le(b, 21);
      return { format: 'webp', width: (bits & 0x3fff) + 1, height: ((bits >>> 14) & 0x3fff) + 1 };
    }
    if (ascii(b, 12, 'VP8 ')) return { format: 'webp', width: u16le(b, 26) & 0x3fff, height: u16le(b, 28) & 0x3fff };
    return null;
  }
  if (b.length >= 26 && b[0] === 0x42 && b[1] === 0x4d) {
    return { format: 'bmp', width: Math.abs(u32le(b, 18) | 0), height: Math.abs(u32le(b, 22) | 0) };
  }
  if (b.length >= 8 && ((b[0] === 0x49 && b[1] === 0x49 && b[2] === 0x2a && b[3] === 0) || (b[0] === 0x4d && b[1] === 0x4d && b[2] === 0 && b[3] === 0x2a))) {
    return { format: 'tiff', ...tiffSize(b) };
  }
  return null;
}

function hasAlpha(b: Uint8Array, s: Sniffed): boolean {
  switch (s.format) {
    case 'png': {
      if (b[25] === 4 || b[25] === 6) return true;
      for (let at = 8; at + 8 <= b.length; at += 12 + u32be(b, at)) {
        if (ascii(b, at + 4, 'tRNS')) return true;
        if (ascii(b, at + 4, 'IDAT')) return false;
      }
      return false;
    }
    case 'webp':
      if (ascii(b, 12, 'VP8X')) return (b[20] & 0x10) !== 0;
      if (ascii(b, 12, 'VP8L')) return ((u32le(b, 21) >>> 28) & 1) === 1;
      return false;
    case 'tiff': {
      const le = b[0] === 0x49;
      const r16 = (at: number) => (le ? u16le(b, at) : u16be(b, at));
      const ifd = le ? u32le(b, 4) : u32be(b, 4);
      if (ifd + 2 > b.length) return false;
      for (let i = 0, n = r16(ifd); i < n && ifd + 14 + i * 12 <= b.length; i++) if (r16(ifd + 2 + i * 12) === 338) return true;
      return false;
    }
    default:
      return false;
  }
}

export function refusalOf(bytes: Uint8Array): RefusalCode | null {
  if (!bytes.length) return 'empty';
  if (bytes.length > MAX_ASSET_BYTES) return 'too_big';
  if (ascii(bytes, 0, '%PDF')) return 'pdf';
  if (bytes.length >= 12 && ascii(bytes, 4, 'ftyp') && ['heic', 'heix', 'hevc', 'heim', 'heis', 'mif1', 'msf1'].some((b) => ascii(bytes, 8, b))) return 'heic';
  const head = new TextDecoder().decode(bytes.subarray(0, 1024)).toLowerCase().replace(/^\ufeff/, '').trimStart();
  if (head.startsWith('<') && head.includes('<svg')) return 'svg';
  const s = sniff(bytes);
  if (!s) return 'format';
  if (!s.width || !s.height) return 'undecodable';
  return null;
}

export function hash12(b: Uint8Array): string {
  let h = 0xcbf29ce484222325n;
  for (const x of b) h = BigInt.asUintN(64, (h ^ BigInt(x)) * 0x100000001b3n);
  return h.toString(16).padStart(16, '0').slice(0, 12);
}

export function decodeBase64(s: string): Uint8Array | null {
  if (typeof s !== 'string' || s.length % 4 !== 0 || !/^[A-Za-z0-9+/]*={0,2}$/.test(s)) return null;
  try {
    const bin = atob(s);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  } catch {
    return null;
  }
}

export function encodeBase64(b: Uint8Array): string {
  let s = '';
  for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode(...b.subarray(i, i + 0x8000));
  return btoa(s);
}

export const MIME: Record<string, string> = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', bmp: 'image/bmp', tiff: 'image/tiff',
};

export interface AssetPlan {
  ext: 'png' | 'jpg' | 'gif';
  mime: string;
  width: number;
  height: number;
  converted: boolean;
  hash: string;
}

export function planAsset(bytes: Uint8Array): AssetPlan | null {
  if (refusalOf(bytes)) return null;
  const s = sniff(bytes);
  if (!s) return null;
  const long = Math.max(s.width, s.height);
  const hash = hash12(bytes);
  if ((s.format === 'png' || s.format === 'jpeg' || s.format === 'gif') && long <= KEEP_MAX_EDGE && bytes.length <= KEEP_MAX_BYTES) {
    const ext = s.format === 'jpeg' ? 'jpg' : s.format;
    return { ext, mime: MIME[s.format], width: s.width, height: s.height, converted: false, hash };
  }
  const ext = s.format === 'png' || s.format === 'gif' || s.format === 'bmp' || hasAlpha(bytes, s) ? 'png' : 'jpg';
  const k = long > CONVERT_EDGE ? CONVERT_EDGE / long : 1;
  return {
    ext,
    mime: MIME[s.format],
    width: Math.max(1, Math.round(s.width * k)),
    height: Math.max(1, Math.round(s.height * k)),
    converted: true,
    hash,
  };
}

export function imageSrcs(body: string): string[] {
  const out: string[] = [];
  for (const m of body.matchAll(/!\[(?:\\.|[^\]\\])*\]\((<[^>]*>|[^)]*)\)/g)) {
    const dest = m[1].trim();
    out.push(dest.startsWith('<') ? dest : (dest.split(/\s/)[0] ?? ''));
  }
  return out;
}

export function refsOf(docPath: string, body: string): string[] {
  const set = new Set<string>();
  for (const src of imageSrcs(body)) {
    const r = resolveAsset(docPath, src);
    if (r) set.add(r);
  }
  return [...set];
}

export function hashOfName(path: string): string | null {
  return /-([0-9a-f]{12})\.(png|jpg|gif)$/.exec(path)?.[1] ?? null;
}
