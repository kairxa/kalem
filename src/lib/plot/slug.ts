const SLUG_MAX = 40;
const FILLER = new Set(['the', 'a', 'an', 'plot', 'plotline', 'alur']);

export function slug(name: string): string {
  const plain = name
    .normalize('NFKD')
    .replace(/\p{M}/gu, '')
    .replace(/['’ʼ]s\b/giu, '')
    .replace(/['’ʼ]/gu, '')
    .toLowerCase();
  const runs = plain.match(/[a-z0-9]+/g) ?? [];
  const kept = runs.filter((w) => !FILLER.has(w));
  let out = (kept.length ? kept : runs).join('-');
  if (out.length > SLUG_MAX) {
    const cut = out.slice(0, SLUG_MAX);
    out = out[SLUG_MAX] !== '-' && cut.includes('-') ? cut.slice(0, cut.lastIndexOf('-')) : cut.replace(/-+$/, '');
  }
  return out || 'plotline';
}

export function uniqueSlug(name: string, taken: Iterable<string>): string {
  const used = new Set(taken);
  const base = slug(name);
  if (!used.has(base)) return base;
  for (let n = 2; ; n++) {
    const id = `${base}-${n}`;
    if (!used.has(id)) return id;
  }
}
