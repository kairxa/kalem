import { KalemError } from '../../ipc';
import type { SyncMessageKey } from '../i18n';

export function rejectionKey(error: unknown, holdStands: boolean): SyncMessageKey {
  const kind = error instanceof KalemError ? error.kind : (error as { kind?: unknown } | null)?.kind;
  if (kind === 'busy') return holdStands ? 'sync.flow.keysHoldBusy' : 'sync.flow.busy';
  if (kind === 'io') return 'sync.flow.io';
  return 'sync.generic.unreachable';
}

export function stripLogin(text: string): string {
  const stripped = text.replace(/[ \-]/g, '');
  return /^[0-9]{16}$/.test(stripped) ? stripped : text;
}

export function mintNumber(): string {
  const digits: string[] = [];
  const buf = new Uint8Array(32);
  while (digits.length < 16) {
    crypto.getRandomValues(buf);
    for (const b of buf) {
      if (b < 250) {
        digits.push(String(b % 10));
        if (digits.length === 16) break;
      }
    }
  }
  return digits.join('');
}

export function displayNumber(digits: string): string {
  return digits.replace(/(\d{4})(?=\d)/g, '$1 ');
}

export function meterKey(score: number): SyncMessageKey {
  if (score <= 1) return 'sync.strength.weak';
  if (score <= 3) return 'sync.strength.mid';
  return 'sync.strength.strong';
}

export function normaliseGroup(text: string): string {
  return text
    .replace(/[\s-]/g, '')
    .toUpperCase()
    .replace(/I|L/g, '1')
    .replace(/O/g, '0');
}

export function kitGroups(key: string): string[] {
  const plain = key.replace(/[ \r\n-]/g, '');
  return Array.from({ length: 7 }, (_, i) => plain.slice(i * 4, i * 4 + 4));
}

export function basename(path: string): string {
  return path.split(/[/\\]/).pop() ?? path;
}
