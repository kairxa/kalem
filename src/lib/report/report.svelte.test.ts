import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { ipc } from '../ipc';
import { emailOk, report } from './report.svelte';
import { registerReportSyncStates } from './syncStates';

const DETAILS = { version: '0.1.0-alpha.1', edition: 'plain', os: 'linux', os_version: 'Ubuntu 24.04.1 LTS', arch: 'x86_64', install_id: '1b4e28ba-2fa1-41d2-883f-0016d3cca427' };
let details: Record<string, unknown> = DETAILS;
let calls: { cmd: string; args: Record<string, unknown> }[] = [];
let answer: unknown = { kind: 'sent', id: 'abc123' };

beforeEach(() => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  details = DETAILS;
  calls = [];
  answer = { kind: 'sent', id: 'abc123' };
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: args as Record<string, unknown> });
    if (cmd === 'report_details') return details;
    if (cmd === 'report_send') return answer;
    if (cmd === 'fonts_list') throw { kind: 'io', message: 'C:\\Users\\me\\x.ttf unreadable' };
    return null;
  });
  report.clear();
});

afterEach(() => {
  clearMocks();
  vi.restoreAllMocks();
});

describe('report store', () => {
  it('emailOk: blank is fine, an address-shaped one is, others are not', () => {
    expect(emailOk('')).toBe(true);
    expect(emailOk('  writer@example.com ')).toBe(true);
    for (const bad of ['writer', '@example.com', 'a@b', 'a@.com', 'a b@example.com', `${'x'.repeat(250)}@example.com`]) expect(emailOk(bad), bad).toBe(false);
  });

  it('one send carries the draft, the language, the window and the recent error kinds (never their messages)', async () => {
    await ipc.fontsList().catch(() => {});
    await report.opened();
    expect(report.details).toEqual(DETAILS);
    expect(report.errors).toEqual(['fonts_list:io']);
    report.story = 'It froze.';
    report.email = ' writer@example.com ';
    report.noAi = true;
    report.shot = { media_type: 'image/png', data: 'iVBORw0K', url: 'data:image/png;base64,iVBORw0K', bytes: 6 };
    await report.send();
    const send = calls.filter((c) => c.cmd === 'report_send');
    expect(send).toHaveLength(1);
    expect(send[0].args.report).toEqual({
      story: 'It froze.',
      email: 'writer@example.com',
      screenshot: { media_type: 'image/png', data: 'iVBORw0K' },
      no_ai: true,
      locale: 'en',
      window: report.window,
      recent_errors: ['fonts_list:io'],
    });
    expect(JSON.stringify(send[0].args)).not.toContain('x.ttf');
    expect(report.phase).toEqual({ kind: 'sent', id: 'abc123' });
    expect([report.story, report.email, report.shot, report.noAi]).toEqual(['', '', null, false]);
  });

  it('a failure keeps the draft; Send is off while sending, empty, or with a bad email', async () => {
    answer = { kind: 'failed', failure: 'offline' };
    expect(report.canSend).toBe(false);
    report.story = 'x';
    report.email = 'nope';
    expect(report.canSend).toBe(false);
    report.email = '';
    expect(report.canSend).toBe(true);
    await report.send();
    expect(report.phase).toEqual({ kind: 'failed', failure: 'offline' });
    expect(report.story).toBe('x');
    await report.opened();
    expect(report.phase).toEqual({ kind: 'editing' });
    expect(report.story).toBe('x');
  });

  it('the copied text: the story, the email and the details, no screenshot', async () => {
    await report.opened();
    report.story = '  Compile fails.  ';
    report.email = 'writer@example.com';
    const text = report.text({ version: 'Version', edition: 'Edition', system: 'System', language: 'Language', window: 'Window', errors: 'Recent errors', install: 'Install ID', email: 'Email' });
    expect(text.split('\n').slice(0, 6)).toEqual(['Compile fails.', '', 'Email: writer@example.com', 'Version: 0.1.0-alpha.1', 'Edition: plain', 'System: linux Ubuntu 24.04.1 LTS (x86_64)']);
    expect(text).toContain(`Install ID: ${DETAILS.install_id}`);
  });

  it('includes sanitized Sync states and opt-in crash log only when checked', async () => {
    const unreg = registerReportSyncStates(() => ['run:running', 'stage:idle', 'bad /home/user/book.md']);
    try {
      details = { ...DETAILS, crash_log: 'ts=1 version=0.1.0 at=src/lib.rs:9:1 msg=boom' };
      await report.opened();
      expect(report.syncStates).toEqual(['run:running', 'stage:idle']);
      expect(report.includeCrashLog).toBe(false);
      report.story = 'Sync froze.';
      await report.send();
      let sent = calls.filter((c) => c.cmd === 'report_send')[0].args.report as Record<string, unknown>;
      expect(sent.sync_states).toEqual(['run:running', 'stage:idle']);
      expect(sent.crash_log).toBeUndefined();

      await report.opened();
      report.story = 'Crash attached.';
      report.includeCrashLog = true;
      await report.send();
      sent = calls.filter((c) => c.cmd === 'report_send')[1].args.report as Record<string, unknown>;
      expect(sent.crash_log).toBe('ts=1 version=0.1.0 at=src/lib.rs:9:1 msg=boom');
      expect(report.includeCrashLog).toBe(false);
    } finally {
      unreg();
    }
  });
});
