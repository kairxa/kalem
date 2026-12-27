const IMAGE_EXTS = ['png', 'jpg', 'jpeg', 'gif', 'webp'];
const SERIES_NUM_RE = /^\d+(\.\d+)*$/;

export function normalizeCoverPath(raw: string | null | undefined): string | null {
  const s = raw?.trim() ?? '';
  if (!s || /[\\\0:]/.test(s) || s.startsWith('/')) return null;
  const segs: string[] = [];
  for (const seg of s.split('/')) {
    if (!seg || seg === '..' || (seg.startsWith('.') && seg !== '.')) return null;
    if (seg !== '.') segs.push(seg);
  }
  if (!segs.length) return null;
  const norm = segs.join('/');
  const dot = norm.lastIndexOf('.');
  if (dot < 0 || !IMAGE_EXTS.includes(norm.slice(dot + 1).toLowerCase())) return null;
  return norm;
}

export function isValidSeriesNumber(raw: string): boolean {
  const s = raw.trim();
  return !s || SERIES_NUM_RE.test(s);
}
