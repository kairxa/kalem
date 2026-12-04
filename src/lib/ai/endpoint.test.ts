import { describe, expect, it } from 'vitest';
import table from '../../../src-tauri/tests/fixtures/contract/ai.json';
import { apiBase, hostOf, isLoopbackUrl, isPlainHttpRemote, listUrl, normalize, requestUrl } from './endpoint';
import type { AiEndpointFormat } from './ipc';

interface Row {
  typed: string;
  format: AiEndpointFormat;
  stored: string | null;
  api?: string;
  request?: string;
  list?: string;
}

describe('custom endpoint URLs (§14 #40)', () => {
  const rows = (table as unknown as { custom_urls: { rows: Row[] } }).custom_urls.rows;
  it.each(rows.map((r) => [r.typed.slice(0, 60), r] as const))('%s', (_, r) => {
    expect(normalize(r.typed)).toBe(r.stored);
    if (r.stored === null) return;
    const api = apiBase(r.format, r.stored);
    expect(api).toBe(r.api);
    expect(requestUrl(r.format, api)).toBe(r.request);
    expect(listUrl(r.format, api)).toBe(r.list);
    expect(normalize(r.stored)).toBe(r.stored);
  });

  it('loopback and plain http', () => {
    expect(isLoopbackUrl('http://127.0.0.1:1234/v1')).toBe(true);
    expect(isLoopbackUrl('http://[::1]:1/v1')).toBe(true);
    expect(isLoopbackUrl('http://LOCALHOST:8080')).toBe(true);
    expect(isLoopbackUrl('http://127.0.0.2')).toBe(false);
    expect(isPlainHttpRemote('http://192.168.1.5:1234/v1')).toBe(true);
    expect(isPlainHttpRemote('http://localhost:1234')).toBe(false);
    expect(isPlainHttpRemote('https://llm.example.org')).toBe(false);
    expect(hostOf('https://llm.example.org:8443/v1')).toBe('llm.example.org:8443');
    expect(hostOf('nope')).toBe('');
  });
});
