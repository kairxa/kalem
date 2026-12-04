import { describe, expect, it } from 'vitest';
import { aiHooks } from './hooks';

describe('the plain hooks', () => {
  it('have no AI page: no label, no section, no edition line', () => {
    expect(aiHooks.flavour).toBe('plain');
    expect(aiHooks.settingsLabel).toBeNull();
    expect(aiHooks.settingsSection()).toBeNull();
    expect(aiHooks.editionLabel()).toBeNull();
  });
});
