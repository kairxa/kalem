export const ASSETS_DIR = '_assets';

const IMAGE_EXTS = ['png', 'jpg', 'jpeg', 'gif', 'webp'] as const;

const SLUG_MAX = 40;

export function resolveAsset(docPath: string, src: string): string | null {
  let s = src.trim();
  if (s.length >= 2 && s.startsWith('<') && s.endsWith('>')) s = s.slice(1, -1).trim();
  s = s.split(/[?#]/)[0];
  let decoded: string;
  try {
    decoded = decodeURIComponent(s);
  } catch {
    return null;
  }
  if (!decoded || decoded.includes('\\') || decoded.includes('\0') || decoded.startsWith('/')) return null;
  if (/^[A-Za-z][A-Za-z0-9+.-]*:/.test(decoded)) return null;
  const segs = decoded.split('/').filter((seg) => seg !== '' && seg !== '.');
  const last = segs.lastIndexOf(ASSETS_DIR);
  if (last >= 0) {
    const rest = segs.slice(last + 1);
    if (!rest.length || rest.includes('..')) return null;
    return `${ASSETS_DIR}/${rest.join('/')}`;
  }
  const base = docPath.split('/');
  base.pop();
  for (const seg of segs) {
    if (seg === '..') {
      if (!base.length) return null;
      base.pop();
    } else base.push(seg);
  }
  if (!base.length || base[0].startsWith('.')) return null;
  return base.join('/');
}

export function relativeAsset(docPath: string, assetPath: string): string {
  const docDir = docPath.split('/');
  docDir.pop();
  const asset = assetPath.split('/');
  const assetDir = asset.slice(0, -1);
  let common = 0;
  while (common < docDir.length && common < assetDir.length && docDir[common] === assetDir[common]) common++;
  const up = Array<string>(docDir.length - common).fill('..');
  return [...up, ...asset.slice(common).map(encodeSegment)].join('/');
}

export function assetSlug(name: string): string {
  const dot = name.lastIndexOf('.');
  const stem = dot > 0 ? name.slice(0, dot) : name;
  const ascii = [...stem.normalize('NFKD')].filter((c) => c.charCodeAt(0) < 128).join('').toLowerCase();
  let out = '';
  for (const c of ascii) {
    if (/[a-z0-9]/.test(c)) out += c;
    else if (!out.endsWith('-')) out += '-';
  }
  const slug = trimDashes(trimDashes(out).slice(0, SLUG_MAX));
  return slug || 'image';
}

export function assetFileName(sourceName: string, hashHex: string, ext: string): string {
  return `${assetSlug(sourceName)}-${hashHex.slice(0, 12)}.${ext}`;
}

export function isImagePath(path: string): boolean {
  const dot = path.lastIndexOf('.');
  return dot >= 0 && (IMAGE_EXTS as readonly string[]).includes(path.slice(dot + 1).toLowerCase());
}

const trimDashes = (s: string) => s.replace(/^-+|-+$/g, '');

function encodeSegment(seg: string): string {
  let out = '';
  for (const b of new TextEncoder().encode(seg)) {
    const c = String.fromCharCode(b);
    out += /[A-Za-z0-9\-._~]/.test(c) && b < 128 ? c : `%${b.toString(16).toUpperCase().padStart(2, '0')}`;
  }
  return out;
}

export type RefusalCode = 'empty' | 'too_big' | 'folder' | 'pdf' | 'heic' | 'svg' | 'format' | 'undecodable' | 'convert' | 'bad_data';

export const REFUSALS: Record<RefusalCode, string> = {
  empty: 'the file is empty',
  too_big: 'the file is over 50 MB',
  folder: "a folder isn't an image",
  pdf: "PDF files can't be used as images",
  heic: "HEIC images aren't supported: save it as JPEG or PNG first",
  svg: "SVG images aren't supported",
  format: 'not an image Kalem can use (PNG, JPEG, GIF, WebP, BMP or TIFF)',
  undecodable: "the image doesn't decode",
  convert: "the image can't be converted",
  bad_data: 'the image data is broken (not base64)',
};

export function refusalCode(message: string): RefusalCode | null {
  for (const [code, text] of Object.entries(REFUSALS) as [RefusalCode, string][]) {
    if (message === text || message.startsWith(`${text}: `)) return code;
  }
  return null;
}
