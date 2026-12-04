import { describe, expect, it } from 'vitest';

import { COMMANDS } from '../ipc';
import { AI_COMMANDS, aiIpc } from './ipc';

const camel = (s: string) => s.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());

describe('AI ipc wrappers', () => {
  it('wraps every AI command and nothing else', () => {
    expect(Object.keys(aiIpc).sort()).toEqual(AI_COMMANDS.map(camel).sort());
  });

  it('AI command names are prefixed and never among the core commands', () => {
    for (const c of AI_COMMANDS) {
      expect(c.startsWith('ai_')).toBe(true);
      expect((COMMANDS as readonly string[]).includes(c)).toBe(false);
    }
  });
});
