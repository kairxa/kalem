import { expect, type Locator, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import type { Locale } from '../../src/lib/i18n/locales';
import type { IpcLogEntry } from '../../src/lib/ipc/index';
import type { AiFailure } from '../../src/lib/ipc/types/AiFailure';
import type { AiModel } from '../../src/lib/ipc/types/AiModel';
import type { AiModelRef } from '../../src/lib/ipc/types/AiModelRef';
import type { AiProviderId } from '../../src/lib/ipc/types/AiProviderId';
import type { SceneMemory } from '../../src/lib/ipc/types/SceneMemory';
import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { appCalls } from './ipc';
import { gotoWelcome, settled, ui } from './ui';

export const AI_PROVIDERS: AiProviderId[] = ['anthropic', 'openai', 'gemini', 'openrouter', 'chatgpt', 'ollama', 'custom'];
export const MCP_EXE = 'C:\\Program Files\\kalem\\kalem-mcp.exe';
export type McpKind = 'claude_desktop' | 'claude_code' | 'codex';
export const MCP_KINDS: { radio: string; kind: McpKind }[] = [
  { radio: 'claude-desktop', kind: 'claude_desktop' },
  { radio: 'claude-code', kind: 'claude_code' },
  { radio: 'codex', kind: 'codex' },
];
export const MEMORY_KEYS = ['v', 'id', 'hash', 'provider', 'model', 'built', 'summary', 'who', 'where', 'when', 'changes', 'entries', 'tokens'];

export type MockReply = { text?: string; failure?: AiFailure; detail?: string | null; hold?: boolean };
export type SigninOutcome = 'ok' | 'denied' | 'timeout' | 'no_plan' | 'not_eligible' | 'hold';

export interface AiRequest {
  provider: AiProviderId;
  model: string;
  kind: 'test' | 'models' | 'memory' | 'signin' | 'task' | 'hosts';
  sceneId?: string;
  text?: string;
  task?: string;
  shared?: string;
  instructions?: string;
  maxOutput?: number | null;
}

export interface AiMockState {
  keys: AiProviderId[];
  chatgpt: { signedIn: boolean; account: string | null; planUsage: boolean };
  settings: {
    model: AiModelRef | null;
    ollamaEndpoint: string;
    keepFresh: boolean;
    custom: { provider: AiProviderId; id: string; context: number | null }[];
    endpoint?: { id: string; name: string; baseUrl: string; format: string } | null;
  };
  consents: Record<string, AiProviderId[]>;
  available: boolean;
  mcpExists: boolean;
}

type Controls = Record<string, (...args: unknown[]) => unknown>;
const run = <T = void>(page: Page, name: string, ...args: unknown[]): Promise<T> =>
  page.evaluate(([n, a]) => (window.__kalemMock!.ai as unknown as Controls)[n as string](...(a as unknown[])), [name, args] as const) as Promise<T>;

export const ai = (page: Page) => ({
  state: () => run<AiMockState>(page, 'state'),
  connect: (provider: AiProviderId, opts: { account?: string; planUsage?: boolean } = {}) => run(page, 'connect', provider, opts),
  sceneDelay: (ms: number) => run(page, 'sceneDelay', ms),
  keepFresh: (on: boolean) => run(page, 'keepFresh', on),
  hostsFailure: (failure: AiFailure | null) => run(page, 'hostsFailure', failure),
  endpoint: (e: { name: string; baseUrl: string; format: string } | null) => run(page, 'endpoint', e),
  model: (m: AiModelRef | null) => run(page, 'model', m),
  reply: (r: MockReply) => run(page, 'reply', r),
  replies: (list: MockReply[]) => run(page, 'replies', list),
  models: (provider: AiProviderId, list: AiModel[] | { failure: AiFailure }) => run(page, 'models', provider, list),
  signin: (provider: AiProviderId, outcome: SigninOutcome) => run(page, 'signin', provider, outcome),
  revokeFails: (on = true) => run(page, 'revokeFails', on),
  release: () => run(page, 'release'),
  holdBuild: (afterScenes: number | null) => run(page, 'holdBuild', afterScenes),
  hold: (what: 'task', at = 0) => run(page, 'hold', what, at),
  dismissed: () => run<string[]>(page, 'dismissed'),
  skipDocs: (ids: string[]) => run(page, 'skipDocs', ids),
  requests: () => run<AiRequest[]>(page, 'requests'),
  keychain: (provider: AiProviderId) => run<string | null>(page, 'keychain', provider),
  chatgptAvailable: (on: boolean) => run(page, 'chatgptAvailable', on),
  mcpExists: (on: boolean) => run(page, 'mcpExists', on),
});

export async function aiCalls(page: Page, since = 0): Promise<IpcLogEntry[]> {
  return (await appCalls(page, since)).filter((e) => e.cmd.startsWith('ai_'));
}

export async function ipcHolds(page: Page, s: string): Promise<boolean> {
  return page.evaluate(
    (needle) => (window.__kalemIpcLog ?? []).some((e) => JSON.stringify(e.result ?? null).includes(needle) || JSON.stringify(e.error ?? null).includes(needle)),
    s,
  );
}

export async function memoryFiles(page: Page): Promise<Record<string, string>> {
  const disk = await page.evaluate(() => window.__kalemMock!.disk());
  return Object.fromEntries(Object.entries(disk).filter(([p]) => p.startsWith('.kalem/ai/')));
}

export const parseMemory = (text: string) => JSON.parse(text) as SceneMemory;

export async function openAiSettings(page: Page): Promise<Locator> {
  if (!(await page.getByTestId('settings-sheet').isVisible())) {
    await page.keyboard.press('Control+Comma');
    await expect(page.getByTestId('settings-sheet')).toBeVisible();
  }
  if ((await page.getByTestId('settings-page').getAttribute('data-page')) !== 'ai') await page.getByTestId('settings-tab-ai').click();
  const section = page.getByTestId('ai-settings');
  await expect(section).toBeVisible();
  await section.scrollIntoViewIfNeeded();
  return section;
}

export function expectedSnippet(kind: McpKind, exe: string, project: string | null): string {
  const folder = project ?? '<project folder>';
  if (kind === 'claude_desktop') {
    return ['{', '  "mcpServers": {', '    "kalem": {', `      "command": ${JSON.stringify(exe)},`, `      "args": [${JSON.stringify(folder)}]`, '    }', '  }', '}'].join('\n');
  }
  if (kind === 'claude_code') {
    const shell = (s: string) => '"' + s.split('"').join('\\"') + '"';
    return ['claude', 'mcp', 'add', 'kalem', '--', shell(exe), shell(folder)].join(' ');
  }
  const toml = (s: string) => (s.includes("'") || [...s].some((c) => c.charCodeAt(0) < 32) ? JSON.stringify(s) : `'${s}'`);
  return `[mcp_servers.kalem]\ncommand = ${toml(exe)}\nargs = [${toml(folder)}]`;
}

export const grouped = (n: number) => n.toLocaleString('en-US');

const root = join(dirname(fileURLToPath(import.meta.url)), '../..');
const aiStrings = (lang: Locale) => JSON.parse(readFileSync(join(root, `src/lib/ai/i18n/${lang}.json`), 'utf8')) as Record<string, string>;
export const aiText = (key: string, lang: Locale = 'en'): string => {
  const v = aiStrings(lang)[key];
  if (v === undefined) throw new Error(`no ${lang} string ${key}`);
  return v;
};

export function aiFailureKinds(): string[] {
  const src = readFileSync(join(root, 'src/lib/ai/failures.ts'), 'utf8');
  const list = /AI_FAILURES\s*=\s*\[([\s\S]*?)\]\s*as const/.exec(src)?.[1] ?? '';
  const kinds = [...list.matchAll(/'([a-z_]+)'/g)].map((m) => m[1]);
  if (kinds.length < 10) throw new Error('could not read AI_FAILURES');
  return kinds;
}

export async function openSampleWith(page: Page, setup?: () => Promise<unknown>): Promise<void> {
  let u = await gotoWelcome(page);
  if (setup) {
    await setup();
    await page.reload();
    u = ui(page);
    await expect(u.welcome).toBeVisible();
  }
  await u.recent(SAMPLE_TITLE).click();
  await expect(u.tree).toBeVisible();
  await expect(u.node('Platform at Dusk')).toBeVisible();
  await settled(page);
}

export async function openMemorySheet(page: Page, phase: 'estimate' | 'any' = 'estimate'): Promise<Locator> {
  await openAiSettings(page);
  await page.getByTestId('ai-memory-build').click();
  const sheet = page.getByTestId('ai-memory-sheet');
  await expect(sheet).toBeVisible();
  if (phase === 'estimate') {
    await expect(sheet).toHaveAttribute('data-phase', 'estimate');
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toBeVisible();
  }
  return sheet;
}

export function changedPaths(before: Record<string, string>, after: Record<string, string>): string[] {
  return [...new Set([...Object.keys(before), ...Object.keys(after)])].filter((k) => before[k] !== after[k]).sort();
}
