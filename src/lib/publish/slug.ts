const RESERVED_SLUGS = new Set([
  'www', 'api', 'app', 'studio', 'admin', 'report', 'mail', 'sync',
  'fonts', 'assets', '_kalem', '_assets', 'static', 'cdn', 'status',
  'help', 'docs', 'support', 'billing', 'auth', 'login', 'logout', 'account',
  'kalem', 'kalemink', 'kalempage', 'kalemsync', 'kalempublish', 'kalemstudio',
  'kalemapp', 'kalemsupport', 'kalemofficial', 'officialkalem', 'kalemid',
  'kalemadmin', 'kalemteam', 'kalemhelp',
  'read', 'discover', 'shelf', 'library', 'browse', 'explore', 'search',
  'directory', 'catalog', 'catalogue', 'books', 'novels', 'manga', 'comics',
  'webtoon', 'webtoons', 'stories', 'serials', 'authors', 'creators',
  'reader', 'readers', 'reading', 'feed', 'rss', 'sitemap', 'robots',
  'official', 'staff', 'team', 'mod', 'moderator', 'moderation',
  'trust', 'safety', 'abuse', 'security', 'legal', 'privacy', 'terms',
  'tos', 'dmca', 'copyright', 'pse', 'komdigi', 'verify', 'verified',
  'blog', 'news', 'press', 'about', 'contact', 'careers', 'community',
  'forum', 'changelog', 'pricing', 'plans', 'checkout', 'pay', 'payment',
  'payments', 'subscribe', 'upgrade', 'store', 'shop', 'voucher', 'vouchers',
  'gift', 'oauth', 'sso', 'signin', 'signup', 'register', 'reset', 'invite',
  'mobile', 'ios', 'android', 'download', 'desktop', 'well-known',
  'staging', 'stage', 'dev', 'devel', 'beta', 'alpha', 'test', 'testing',
  'sandbox', 'demo', 'preview', 'internal', 'ops', 'metrics', 'telemetry',
  'edge', 'origin', 'media', 'img', 'image', 'images', 'files',
  'upload', 'uploads', 'ftp', 'smtp', 'imap', 'pop', 'pop3', 'webmail',
  'ns1', 'ns2', 'dns', 'vpn', 'proxy', 'root', 'system',
  'null', 'undefined', 'localhost', 'example',
]);

export function slugifyTitle(title: string): string {
  const base = title
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .replace(/-{2,}/g, '-')
    .slice(0, 40)
    .replace(/-+$/g, '');
  if (base.length >= 3 && validateNewSiteSlug(base) === null) return base;
  const fallback = base ? `${base}-book`.slice(0, 40).replace(/-+$/g, '') : 'my-book';
  return validateNewSiteSlug(fallback) === null ? fallback : 'my-book';
}

export function validateNewSiteSlug(slug: string): 'syntax' | 'reserved' | 'pattern' | null {
  if (slug.length < 3 || slug.length > 40) return 'syntax';
  if (!/^[a-z0-9][a-z0-9-]*[a-z0-9]$/.test(slug)) return 'syntax';
  if (slug.startsWith('xn--')) return 'syntax';
  if (RESERVED_SLUGS.has(slug)) return 'reserved';
  if (
    slug.startsWith('kalem-') ||
    slug.endsWith('-kalem') ||
    slug.includes('-kalem-') ||
    slug.includes('--')
  ) {
    return 'pattern';
  }
  return null;
}

export function normalizeLangTag(input: string): string | null {
  const cleaned = input.trim().replace(/_/g, '-');
  if (!cleaned || cleaned.length > 20) return null;
  const parts = cleaned.split('-');
  if (parts.some((p) => !p)) return null;
  if (!/^[a-zA-Z]{2,3}$/.test(parts[0])) return null;
  const out = [parts[0].toLowerCase()];
  for (let i = 1; i < parts.length; i++) {
    const part = parts[i];
    if (!/^[a-zA-Z0-9]{2,8}$/.test(part)) return null;
    if (part.length === 4 && /^[a-zA-Z]+$/.test(part)) {
      out.push(part[0].toUpperCase() + part.slice(1).toLowerCase());
    } else if (part.length === 2 && /^[a-zA-Z]+$/.test(part)) {
      out.push(part.toUpperCase());
    } else {
      out.push(part.toLowerCase());
    }
  }
  return out.join('-');
}
