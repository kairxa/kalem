import { execFileSync } from 'node:child_process';
import { describe, expect, it } from 'vitest';

describe('tidy-tmp.sh', () => {
  it('its --self-test passes: the dry run lists exactly the leftovers, --apply keeps everything else', () => {
    const out = execFileSync('bash', ['scripts/tidy-tmp.sh', '--self-test'], { encoding: 'utf8' });
    expect(out).toContain('self-test: ok');
    expect(out).not.toContain('FAIL');
  });
});
