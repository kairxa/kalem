import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { sync } from './sync';
import { SYNC_SAMPLES } from './sync-samples';
import { SYNC_COMMANDS } from './types/sync-commands';
import argsTable from './sync-args.json';

const camel = (s: string) => s.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());

beforeEach(() => {
  window.__kalemIpcLog = [];
  vi.spyOn(console, 'debug').mockImplementation(() => {});
});

afterEach(() => {
  clearMocks();
  vi.restoreAllMocks();
});

describe('sync wrappers', () => {
  it('wraps every sync command and nothing else', () => {
    expect(Object.keys(sync).sort()).toEqual(SYNC_COMMANDS.map(camel).sort());
  });

  it('sends camelCase args and returns the result', async () => {
    const seen: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      seen.push({ cmd, args });
      return { kind: 'changed' };
    });
    const res = await sync.syncPasswordChange('a', 'b', true);
    expect(res).toEqual({ kind: 'changed' });
    expect(seen).toEqual([
      {
        cmd: 'sync_password_change',
        args: { currentPassword: 'a', newPassword: 'b', signOutOthers: true },
      },
    ]);
  });

  it('S7: every wrapper sends its required args and only known keys', async () => {
    expect(Object.keys(SYNC_SAMPLES).sort()).toEqual([...SYNC_COMMANDS].sort());
    const seen = new Map<string, Record<string, unknown>>();
    mockIPC((cmd, args) => {
      seen.set(cmd, (args ?? {}) as Record<string, unknown>);
      return null;
    });
    const { _comment: _ignored, ...table } = argsTable;
    void _ignored;
    for (const cmd of SYNC_COMMANDS) {
      const entry = table[cmd] as { required: string[]; optional: string[] };
      expect(entry, `${cmd} is in sync-args.json`).toBeDefined();
      const fn = sync[camel(cmd) as keyof typeof sync] as (...a: never[]) => Promise<unknown>;
      const keys = [...entry.required, ...entry.optional];
      const sample = SYNC_SAMPLES[cmd];
      await fn(...keys.map((k) => sample[k]) as never[]);
      const sent = seen.get(cmd) ?? {};
      for (const k of entry.required) expect(sent, `${cmd} sends ${k}`).toHaveProperty(k);
      for (const k of Object.keys(sent)) {
        expect(entry.required.includes(k) || entry.optional.includes(k), `${cmd} sends a known key`).toBe(true);
      }
    }
  });
});
