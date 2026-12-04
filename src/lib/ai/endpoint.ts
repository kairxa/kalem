import type { AiEndpointFormat } from './ipc';

const MAX_URL = 2048;
export const MAX_NAME = 40;

export function normalize(raw: string): string | null {
  const t = raw.trim();
  if (!t || [...t].length > MAX_URL || t.includes('@') || t.includes('?') || t.includes('#')) return null;
  let u: URL;
  try {
    u = new URL(t);
  } catch {
    return null;
  }
  if ((u.protocol !== 'http:' && u.protocol !== 'https:') || !u.hostname || u.username || u.password || u.search || u.hash) return null;
  const s = u.href.replace(/\/+$/, '');
  return [...s].length > MAX_URL ? null : s;
}

function split(url: string): [string, string] {
  const after = url.indexOf('://') + 3;
  const slash = url.indexOf('/', after);
  return slash < 0 ? [url, ''] : [url.slice(0, slash), url.slice(slash)];
}

export function apiBase(format: AiEndpointFormat, base: string): string {
  const [head, p] = split(base.replace(/\/+$/, ''));
  let path = p;
  if (format === 'openai_chat') {
    let explicit = false;
    for (const tail of ['/chat/completions', '/models']) {
      if (path.endsWith(tail)) {
        path = path.slice(0, -tail.length);
        explicit = true;
        break;
      }
    }
    if (!path && !explicit) path = '/v1';
  } else {
    for (const tail of ['/v1/messages', '/v1/models', '/v1']) {
      if (path.endsWith(tail)) {
        path = path.slice(0, -tail.length);
        break;
      }
    }
  }
  return head + path;
}

export const requestUrl = (format: AiEndpointFormat, api: string): string => (format === 'openai_chat' ? `${api}/chat/completions` : `${api}/v1/messages`);
export const listUrl = (format: AiEndpointFormat, api: string): string => (format === 'openai_chat' ? `${api}/models` : `${api}/v1/models?limit=1000`);

export function hostOf(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return '';
  }
}

export function isLoopbackUrl(url: string): boolean {
  try {
    return ['127.0.0.1', '[::1]', 'localhost'].includes(new URL(url).hostname.toLowerCase());
  } catch {
    return false;
  }
}

export const isPlainHttpRemote = (url: string): boolean => url.toLowerCase().startsWith('http://') && !isLoopbackUrl(url);
