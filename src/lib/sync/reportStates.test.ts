import { describe, expect, it } from 'vitest';

import stateFixtures from '../../dev/sync-state-fixtures.json';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import { SyncStateHistory, syncStateTokens } from './reportStates';

const states = stateFixtures as Record<string, SyncSnapshot>;

describe('syncStateTokens', () => {
  it('emits only closed enum tokens and never leaks titles, paths, or custom codes', () => {
    const snap: SyncSnapshot = {
      ...structuredClone(states['stop-426']),
      offline: true,
      notice_code: { kind: 'other', code: 'SECRET_CUSTOM_CODE' },
      ask: {
        kind: 'bulk_delete',
        id: { kind: 'bulk_delete' },
        question: 1,
        n: 5,
        titles: ['Secret Chapter Title', 'Another Secret'],
      },
    };
    const tokens = syncStateTokens(snap);
    expect(tokens).toContain('run:running');
    expect(tokens).toContain('network:offline');
    expect(tokens).toContain('notice:other');
    expect(tokens).toContain('ask:bulk_delete');
    expect(tokens.join(' ')).not.toContain('SECRET_CUSTOM_CODE');
    expect(tokens.join(' ')).not.toContain('Secret Chapter');
    for (const token of tokens) expect(token).toMatch(/^[a-z0-9_]+:[a-z0-9_]+$/);
  });

  it('records transitions across snapshots without exceeding 20 tokens', () => {
    const hist = new SyncStateHistory();
    hist.record({ ...structuredClone(states['stop-426']), account: null, stop: null });
    hist.record({ ...structuredClone(states['stop-426']), live_off: true });
    const list = hist.read();
    expect(list).toContain('account:signed_out');
    expect(list).toContain('stop:client_too_old');
    expect(list).toContain('live:off_1003');
    for (const token of list) expect(token).toMatch(/^[a-z0-9_]+:[a-z0-9_]+$/);
    expect(list.length).toBeLessThanOrEqual(20);
    hist.clear();
    expect(hist.read()).toEqual([]);
  });
});
