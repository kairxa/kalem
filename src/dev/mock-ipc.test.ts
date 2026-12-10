import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { call } from '../lib/ipc/index';
import type { SyncSnapshot } from '../lib/ipc/types/SyncSnapshot';
import './mock-ipc';
import { MOCK_LOGIN, MOCK_PASSWORD } from './mock-sync';

beforeEach(() => {
  window.__kalemIpcLog = [];
  vi.spyOn(console, 'debug').mockImplementation(() => {});
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe('mock sync reset', () => {
  it('rebuilds the sync table from the new config', async () => {
    const mock = window.__kalemMock!;
    await expect(call('sync_status')).rejects.toThrow(/not found/);
    mock.reset({ capabilities: { sync: true } });
    expect(await call<{ sync: boolean; publish: boolean }>('app_capabilities')).toEqual({ sync: true, publish: false });
    expect((await call<SyncSnapshot>('sync_status')).account).toBeNull();
    await call('sync_signup_start');
    await call('sync_signup_finish', {
      login: { kind: 'username', value: MOCK_LOGIN },
      password: MOCK_PASSWORD,
    });
    expect((await call<SyncSnapshot>('sync_status')).account).not.toBeNull();
    mock.reset({ capabilities: { sync: true } });
    expect((await call<SyncSnapshot>('sync_status')).account).toBeNull();
    mock.reset();
    await expect(call('sync_status')).rejects.toThrow(/not found/);
  });
});
