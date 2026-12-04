export function themeFileName(sourceName: string): string {
  const stem = sourceName.toLowerCase().endsWith('.json') ? sourceName.slice(0, -'.json'.length) : sourceName;
  let s = stem
    .normalize('NFKD')
    .replace(/[^\x00-\x7f]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
  s = s.slice(0, 40).replace(/-+$/g, '');
  return `${s || 'theme'}.json`;
}

export const baseName = (p: string) => p.split(/[\\/]/).pop() ?? '';
