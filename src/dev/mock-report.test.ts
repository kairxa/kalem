import { describe, expect, it } from 'vitest';

import type { ReportDraft } from '../lib/ipc/types/ReportDraft';
import { checkDraft, MOCK_INSTALL_ID, MockReport, SCREENSHOT_MAX } from './mock-report';

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==';
const draft = (over: Partial<ReportDraft> = {}): ReportDraft => ({ story: 'a story', no_ai: false, locale: 'en', recent_errors: [], ...over });

describe('mock report', () => {
  it('refuses what Rust refuses, with the same words', () => {
    expect(checkDraft(draft({ story: '   ' }))?.message).toContain('empty');
    expect(checkDraft(draft({ story: 'x'.repeat(10_001) }))?.message).toContain('longer');
    expect(checkDraft(draft({ story: 'é'.repeat(10_000) }))).toBeNull();
    expect(checkDraft(draft({ email: 'not an address' }))?.message).toContain('email');
    expect(checkDraft(draft({ email: '' }))).toBeNull();
    expect(checkDraft(draft({ screenshot: { media_type: 'image/gif', data: PNG } }))?.message).toContain('PNG');
    expect(checkDraft(draft({ screenshot: { media_type: 'image/png', data: '!!!' } }))?.message).toContain('readable');
    expect(checkDraft(draft({ screenshot: { media_type: 'image/png', data: 'A'.repeat(Math.ceil(((SCREENSHOT_MAX + 3) * 4) / 3)) } }))?.message).toContain('2 MB');
    expect(checkDraft(draft({ screenshot: { media_type: 'image/png', data: `data:image/png;base64,${PNG}` } }))).toBeNull();
    expect(checkDraft(draft())).toBeNull();
  });

  it('details follow the running version and flavour; send records the draft and answers as set; hold waits', async () => {
    const r = new MockReport(() => ({ version: '0.1.0-alpha.2', flavour: 'ai' }));
    expect(r.details()).toEqual({ version: '0.1.0-alpha.2', edition: 'ai', os: 'windows', os_version: '10.0.26100', arch: 'x86_64', install_id: MOCK_INSTALL_ID });
    expect(await r.send(draft())).toEqual({ kind: 'sent', id: 'r3f8a2c91d' });
    r.next = { kind: 'failed', failure: 'offline' };
    r.hold();
    let done = false;
    const p = r.send(draft({ story: 'second' })).then((x) => ((done = true), x));
    await Promise.resolve();
    expect(done).toBe(false);
    r.release();
    expect(await p).toEqual({ kind: 'failed', failure: 'offline' });
    expect(r.sent.map((d) => d.story)).toEqual(['a story', 'second']);
    await expect(r.send(draft({ story: '' }))).rejects.toMatchObject({ kind: 'invalid' });
    expect(r.sent).toHaveLength(2);
  });
});
