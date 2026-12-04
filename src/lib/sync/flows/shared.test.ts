import { describe, expect, it } from 'vitest';

import { KalemError } from '../../ipc';
import {
  basename,
  displayNumber,
  kitGroups,
  meterKey,
  mintNumber,
  normaliseGroup,
  rejectionKey,
  stripLogin,
} from './shared';

describe('flow rejections', () => {
  it('maps busy by the hold, io to the files, and anything else to the connection', () => {
    expect(rejectionKey(new KalemError('sync_signin', 'busy', 'x'), true)).toBe('sync.flow.keysHoldBusy');
    expect(rejectionKey(new KalemError('sync_signin', 'busy', 'x'), false)).toBe('sync.flow.busy');
    expect(rejectionKey(new KalemError('sync_signin', 'io', 'x'), true)).toBe('sync.flow.io');
    expect(rejectionKey(new KalemError('sync_signin', 'internal', 'x'), false)).toBe('sync.generic.unreachable');
    expect(rejectionKey(new KalemError('sync_signin', 'invalid', 'x'), false)).toBe('sync.generic.unreachable');
    expect(rejectionKey({ kind: 'busy', message: 'x' }, false)).toBe('sync.flow.busy');
    expect(rejectionKey({ kind: 'io', message: 'x' }, false)).toBe('sync.flow.io');
    expect(rejectionKey('gone', false)).toBe('sync.generic.unreachable');
    expect(rejectionKey(null, false)).toBe('sync.generic.unreachable');
  });
});

describe('number logins', () => {
  it('mints 16 digits, shows them spaced, and strips what the writer types', () => {
    const n = mintNumber();
    expect(n).toMatch(/^[0-9]{16}$/);
    expect(displayNumber(n)).toBe(`${n.slice(0, 4)} ${n.slice(4, 8)} ${n.slice(8, 12)} ${n.slice(12)}`);
    expect(displayNumber('1234567890123456')).toBe('1234 5678 9012 3456');
    expect(stripLogin('1234 5678 9012 3456')).toBe('1234567890123456');
    expect(stripLogin('1234-5678-9012-3456')).toBe('1234567890123456');
    expect(stripLogin('1234567890123456')).toBe('1234567890123456');
    expect(stripLogin('layang-layang')).toBe('layang-layang');
    expect(stripLogin('1234 5678')).toBe('1234 5678');
    expect(stripLogin('  pengguna  ')).toBe('  pengguna  ');
  });
});

describe('the meter and the gate', () => {
  it('words the score 0–1 too easy, 2–3 getting there, 4 strong enough', () => {
    expect([0, 1].map(meterKey)).toEqual(['sync.strength.weak', 'sync.strength.weak']);
    expect([2, 3].map(meterKey)).toEqual(['sync.strength.mid', 'sync.strength.mid']);
    expect(meterKey(4)).toBe('sync.strength.strong');
  });

  it('compares a typed group like Rust: folded, spaceless, I/L to 1, O to 0', () => {
    expect(normaliseGroup('ab12')).toBe('AB12');
    expect(normaliseGroup('a b-1 2')).toBe('AB12');
    expect(normaliseGroup('ab\n12')).toBe('AB12');
    expect(normaliseGroup('ilO0')).toBe('1100');
    expect(kitGroups('AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG')).toEqual(['AAAA', 'BBBB', 'CCCC', 'DDDD', 'EEEE', 'FFFF', 'GGGG']);
    expect(kitGroups('AAAABBBBCCCCDDDDEEEEFFFFGGGG')).toEqual(['AAAA', 'BBBB', 'CCCC', 'DDDD', 'EEEE', 'FFFF', 'GGGG']);
    expect(kitGroups('AAAA BBBB CCCC DDDD EEEE FFFF GGGG')).toEqual(['AAAA', 'BBBB', 'CCCC', 'DDDD', 'EEEE', 'FFFF', 'GGGG']);
    expect(kitGroups('AAAA\nBBBB\r\nCCCC\nDDDD\nEEEE\nFFFF\nGGGG')).toEqual(['AAAA', 'BBBB', 'CCCC', 'DDDD', 'EEEE', 'FFFF', 'GGGG']);
  });

  it('basenames either separator', () => {
    expect(basename('/tmp/kit.txt')).toBe('kit.txt');
    expect(basename('C:\\Books\\kit.txt')).toBe('kit.txt');
    expect(basename('kit.txt')).toBe('kit.txt');
  });
});
