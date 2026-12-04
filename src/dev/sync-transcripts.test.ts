import { describe, expect, it } from 'vitest';
import {
  MOCK_KIT_DAY,
  MOCK_LIMIT_LOGIN,
  MOCK_LIMIT_PASSWORD,
  MOCK_LOGIN,
  MOCK_PASSWORD,
  createSyncMock,
} from './mock-sync';
import deviceLimitAndReplace from './sync-transcripts/device-limit-and-replace.json';
import keysFlow from './sync-transcripts/keys-not-saved-busy-retry-discard.json';
import removeThisDevice from './sync-transcripts/remove-this-device.json';
import rotateWhilePending from './sync-transcripts/rotate-while-pending.json';
import signinAsAnother from './sync-transcripts/signin-as-another-with-kit-pending.json';
import signoutWithPending from './sync-transcripts/signout-with-kit-pending.json';
import signupToKitDone from './sync-transcripts/signup-to-kit-done.json';

type MockSync = ReturnType<typeof createSyncMock>;

interface Step {
  command: string;
  args: Record<string, unknown>;
  reply: unknown;
  snapshot: Record<string, unknown>;
}

interface Transcript {
  flow: string;
  steps: Step[];
}

const OTHER_LOGIN = 'kunang-kunang';
const KEYS_RETRY_LOGIN = 'cahaya-bulan';

const KIT_SHAPE = /^[0-9A-Z]{4}(-[0-9A-Z]{4}){6}$/;

const TRANSCRIPTS: Record<string, Transcript> = {
  'signup-to-kit-done': signupToKitDone as Transcript,
  'signout-with-kit-pending': signoutWithPending as Transcript,
  'signin-as-another-with-kit-pending': signinAsAnother as Transcript,
  'device-limit-and-replace': deviceLimitAndReplace as Transcript,
  'keys-not-saved-busy-retry-discard': keysFlow as Transcript,
  'rotate-while-pending': rotateWhilePending as Transcript,
  'remove-this-device': removeThisDevice as Transcript,
};

function loadTranscript(name: string): Transcript {
  return TRANSCRIPTS[name];
}

function project(snapshot: Record<string, unknown>): unknown {
  return snapshot;
}

function expectReply(command: string, recorded: unknown, live: unknown): void {
  if (command === 'sync_kit') {
    const want = recorded as { login: string; key: string; unconfirmed: boolean } | null;
    const got = live as { login: string; key: string; unconfirmed: boolean } | null;
    expect(got).not.toBeNull();
    expect(got!.login).toBe(want!.login);
    expect(got!.key).toMatch(KIT_SHAPE);
    expect(got!.unconfirmed).toBe(want!.unconfirmed);
    return;
  }
  if (command === 'sync_signin' && (recorded as { kind?: string }).kind === 'device_limit') {
    const want = (recorded as { devices: { id: string; platform: string; added_day: string; seen_day: string }[] }).devices;
    const got = (live as { kind: string; devices: { id: string; platform: string; added_day: string; seen_day: string }[] });
    expect(got.kind).toBe('device_limit');
    expect(got.devices).toHaveLength(want.length);
    for (const [i, row] of want.entries()) {
      expect(typeof got.devices[i].id).toBe('string');
      expect(got.devices[i].id).toHaveLength(26);
      expect(got.devices[i].platform).toBe(row.platform);
      expect(got.devices[i].added_day).toBe(row.added_day);
      expect(got.devices[i].seen_day).toBe(row.seen_day);
    }
    return;
  }
  expect(live).toEqual(recorded);
}

interface ReplayContext {
  mock: MockSync;
  flow: string;
  signups: number;
  lastLimit: { kind: string; devices: { id: string }[] } | null;
  thisId: string | null;
}

async function liveArgs(ctx: ReplayContext, command: string, recorded: Record<string, unknown>): Promise<Record<string, unknown>> {
  switch (command) {
    case 'sync_signup_finish': {
      ctx.signups += 1;
      const value =
        ctx.flow === 'signin-as-another-with-kit-pending' && ctx.signups > 1
          ? OTHER_LOGIN
          : ctx.flow === 'keys-not-saved-busy-retry-discard' && ctx.signups > 1
            ? KEYS_RETRY_LOGIN
            : MOCK_LOGIN;
      return { login: { kind: 'username', value }, password: MOCK_PASSWORD };
    }
    case 'sync_signin':
      return ctx.flow === 'device-limit-and-replace'
        ? { login: MOCK_LIMIT_LOGIN, password: MOCK_LIMIT_PASSWORD }
        : { login: MOCK_LOGIN, password: MOCK_PASSWORD };
    case 'sync_signin_replace':
      if (!ctx.lastLimit) throw new Error('replace without a limit');
      return { id: ctx.lastLimit.devices[1].id };
    case 'sync_recovery_rotate':
      return { password: MOCK_PASSWORD };
    case 'sync_device_remove':
      if (!ctx.thisId) {
        const listed = (await ctx.mock.handle('sync_devices', {})) as {
          kind: string;
          devices: { id: string; this: boolean }[];
        };
        ctx.thisId = listed.devices.find((row) => row.this)!.id;
      }
      return { id: ctx.thisId };
    case 'sync_keys_retry':
      return { choice: recorded['choice'] };
    default:
      return {};
  }
}

async function replayFlow(name: string): Promise<void> {
  const transcript = loadTranscript(name);
  expect(transcript.flow).toBe(name);
  const mock = createSyncMock({ capabilities: { sync: true } });
  const ctx: ReplayContext = { mock, flow: name, signups: 0, lastLimit: null, thisId: null };
  for (const step of transcript.steps) {
    if (
      step.command === 'sync_signup_finish' &&
      (step.reply as { kind?: string }).kind === 'keys_not_saved'
    ) {
      mock.answer('sync_signup_finish', 'keys_not_saved');
    }
    const args = await liveArgs(ctx, step.command, step.args);
    const reply = await mock.handle(step.command, args).then(
      (ok) => ok,
      (error: unknown) => ({ error }),
    );
    if (step.command === 'sync_signup_start') mock.passChallenge();
    if (step.command === 'sync_signin' && (reply as { kind?: string }).kind === 'device_limit') {
      ctx.lastLimit = reply as { kind: string; devices: { id: string }[] };
    }
    expectReply(step.command, step.reply, reply);
    const snapshot = await mock.handle('sync_status', {});
    expect(project(snapshot as unknown as Record<string, unknown>)).toEqual(project(step.snapshot));
  }
}

describe('transcript replays', () => {
  it('replays every flow', async () => {
    expect(MOCK_KIT_DAY).toBe('2027-01-15');
    for (const name of [
      'signup-to-kit-done',
      'signout-with-kit-pending',
      'signin-as-another-with-kit-pending',
      'device-limit-and-replace',
      'keys-not-saved-busy-retry-discard',
      'rotate-while-pending',
      'remove-this-device',
    ]) {
      await replayFlow(name);
    }
  }, 30_000);

  it('redacts every secret the transcripts record', () => {
    for (const [name, transcript] of Object.entries(TRANSCRIPTS)) {
      const text = JSON.stringify(transcript);
      expect(text, name).not.toContain(MOCK_PASSWORD);
      expect(text, name).not.toContain('ks1_');
      expect(text, name).not.toMatch(/[0-9A-Z]{4}(-[0-9A-Z]{4}){6}/);
      expect(text, name).not.toContain('kunang-kunang');
      expect(text, name).not.toContain('limit-reader');
      expect(text, name).toContain('[redacted]');
    }
  });
});
