import { describe, expect, it } from 'vitest';
import contract from '../../src-tauri/tests/fixtures/contract/update.json';
import { isEligible, isNewer, MockUpdate, nameOk, shouldRequest, urlOk } from './mock-update';

const HOUR = 3600 * 1000;
const NOW = Date.UTC(2026, 9, 27, 12);

describe('mock updater: the contract (update.json)', () => {
  it('orders versions by precedence and channel eligibility', () => {
    for (const r of contract.versions) expect(isNewer(r.current, r.offered), `${r.current} → ${r.offered}`).toBe(r.newer);
    for (const r of contract.eligible) expect(isEligible(r.current, r.offered), `eligible ${r.current} → ${r.offered}`).toBe(r.eligible);
  });

  it('asks the server only as the gate says', () => {
    expect(contract.gate.rows.length).toBeGreaterThanOrEqual(14);
    for (const r of contract.gate.rows) {
      const f = { auto: r.auto, note_seen: r.note_seen, checked_at: r.checked_hours_ago === null ? null : NOW - r.checked_hours_ago * HOUR, last_found: r.last_found };
      const running = 'running' in r && typeof r.running === 'string' ? r.running : contract.gate.running;
      expect(shouldRequest(f, r.disabled as never, r.manual, NOW, running), r.name).toBe(r.request);
    }
  });

  it('checks the flavour by name and the URL by origin', () => {
    for (const r of contract.flavour) expect(nameOk(r.url, r.flavour as 'plain' | 'ai'), r.name).toBe(r.name_ok);
    for (const r of contract.urls) expect(urlOk(r.url, r.endpoint), r.name).toBe(r.ok);
  });
});

describe('mock updater: the state machine', () => {
  const on = (extra = {}) => new MockUpdate({ on: true, version: '0.1.0-alpha.1', note_seen: true, ...extra });

  it('is disabled by default and never logs a request', async () => {
    const m = new MockUpdate();
    expect((await m.check(true)).state).toBe('disabled');
    expect(m.log).toEqual([]);
  });

  it('auto off: no automatic request; Check now: one', async () => {
    const m = on({ auto: false });
    await m.check(false);
    expect(m.log).toEqual([]);
    await m.check(true);
    expect(m.log).toEqual([{ kind: 'manifest', manual: true }]);
  });

  it('two concurrent checks make one request', async () => {
    const m = on();
    await Promise.all([m.check(true), m.check(true)]);
    expect(m.log.filter((l) => l.kind === 'manifest')).toHaveLength(1);
  });

  it('an offer downloads, then is ready with its notes (cut to 2,000)', async () => {
    const m = on();
    m.setOffer({ version: '0.1.0-alpha.2', notes: 'x'.repeat(2500) });
    const s = await m.check(false);
    expect(s.state).toBe('downloading');
    expect(s.offer?.notes).toBeNull();
    await new Promise((r) => setTimeout(r, 10));
    expect(m.status().state).toBe('ready');
    expect(m.status().offer?.notes).toHaveLength(2000);
  });

  it('refuses the other flavour before and after the download, and a URL off kalem.ink', async () => {
    const before = on();
    before.setOffer({ version: '0.1.0-alpha.2', url: 'https://dl.kalem.ink/alpha/0.1.0-alpha.2/kalem-ai_0.1.0-alpha.2_x64-setup.exe' });
    expect((await before.check(true)).failure).toBe('wrong_flavour');
    expect(before.log.some((l) => l.kind === 'download')).toBe(false);
    const after = on();
    after.setOffer({ version: '0.1.0-alpha.2', signedFile: 'kalem-ai_0.1.0-alpha.2_x64-setup.exe' });
    await after.check(true);
    await new Promise((r) => setTimeout(r, 10));
    expect(after.status().failure).toBe('wrong_flavour');
    const off = on();
    off.setOffer({ version: '0.1.0-alpha.2', url: 'https://example.com/kalem_0.1.0-alpha.2_x64-setup.exe' });
    expect((await off.check(true)).failure).toBe('bad_manifest');
  });

  it('auto off cancels an automatic download', async () => {
    const m = on();
    m.hold();
    m.setOffer({ version: '0.1.0-alpha.2' });
    await m.check(false);
    m.settingsSet({ auto: false });
    expect(m.status().state).toBe('idle');
  });

  it('install records the one-shot; a failure before the hook removes it; take_restart returns it once', async () => {
    const m = on();
    m.setOffer({ version: '0.1.0-alpha.2' });
    await m.check(true);
    await new Promise((r) => setTimeout(r, 10));
    expect(() => m.install('/p', true)).toThrow(expect.objectContaining({ kind: 'busy' }));
    m.installFailure = 'before';
    const failed = m.install('/p', false);
    expect([failed.state, failed.failure]).toEqual(['ready', 'install']);
    expect(m.takeRestart()).toBeNull();
    m.installFailure = null;
    m.install('/p', false);
    expect(m.installCount).toBe(1);
    expect(m.takeRestart()).toEqual({ from: '0.1.0-alpha.1', to: '0.1.0-alpha.2', ok: true, reopen: '/p' });
    expect(m.takeRestart()).toBeNull();
  });

  it('stable build derives stable endpoint, ignores prerelease offers, and accepts stable upgrades', async () => {
    const m = new MockUpdate({ on: true, version: '0.2.0', note_seen: true });
    expect(m.endpoint).toBe('https://updates.kalem.ink/stable.json');
    expect(new MockUpdate({ on: true, version: '0.2.0', flavour: 'ai', note_seen: true }).endpoint).toBe('https://updates.kalem.ink/stable-ai.json');
    m.setOffer({ version: '0.3.0-beta.1' });
    expect((await m.check(true)).state).toBe('none');
    expect(m.log.some((l) => l.kind === 'download')).toBe(false);
    m.setOffer({ version: '0.2.1' });
    await m.check(true);
    await new Promise((r) => setTimeout(r, 10));
    expect(m.status().state).toBe('ready');
    expect(m.status().offer?.version).toBe('0.2.1');
  });
});
