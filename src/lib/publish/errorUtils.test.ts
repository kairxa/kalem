import { describe, expect, it } from 'vitest';

import { toUiError } from './errorUtils';

describe('publish errorUtils', () => {
  it('classifies bare Sync federation error codes before busy fallback', () => {
    for (const code of [
      'sync_sign_in_required',
      'sync_unavailable',
      'keychain_unavailable',
      'client_too_old',
      'network',
      'timeout',
    ]) {
      expect(toUiError({ kind: 'busy', message: code }).code).toBe(code);
    }
  });

  it('classifies publish api errors and raw fallback messages', () => {
    expect(toUiError({ kind: 'io', message: 'publish api error 401: unauthorized' }).code).toBe('unauthorized');
    expect(toUiError({ kind: 'io', message: 'client too old (minimum 0.1.0-beta.2)' }).code).toBe('client_too_old');
    expect(toUiError({ kind: 'io', message: 'the network failed' }).code).toBe('network');
    expect(toUiError({ kind: 'io', message: 'the request timed out' }).code).toBe('timeout');
    expect(toUiError({ kind: 'io', message: 'service unavailable' }).code).toBe('unavailable');
    expect(toUiError({ kind: 'io', message: 'rate limited' }).code).toBe('rate');
    expect(toUiError({ kind: 'io', message: 'server contract 0.11 is older than 0.12' }).code).toBe('contract_mismatch');
    expect(toUiError({ kind: 'busy', message: 'Another Publish operation is already running' }).code).toBe('busy');
  });
});
