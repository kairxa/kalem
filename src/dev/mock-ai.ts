import memoryPrompt from '../../src-tauri/resources/ai/memory-prompt.v1.txt?raw';
import { AI_COMMANDS } from '../lib/ipc/types/ai-commands';
import { AI_MEMORY_PROGRESS } from '../lib/ipc/types/ai-events';
import type { AiConsent } from '../lib/ipc/types/AiConsent';
import type { AiCustomModel } from '../lib/ipc/types/AiCustomModel';
import type { AiEndpointFormat } from '../lib/ipc/types/AiEndpointFormat';
import type { AiEndpointInput } from '../lib/ipc/types/AiEndpointInput';
import { apiBase, isLoopbackUrl, normalize, requestUrl } from '../lib/ai/endpoint';
import type { AiFailure } from '../lib/ipc/types/AiFailure';
import type { AiMcpInfo } from '../lib/ipc/types/AiMcpInfo';
import type { AiMemoryBuilt } from '../lib/ipc/types/AiMemoryBuilt';
import type { AiMemoryEstimate } from '../lib/ipc/types/AiMemoryEstimate';
import type { AiMemoryFailed } from '../lib/ipc/types/AiMemoryFailed';
import type { AiMemoryRef } from '../lib/ipc/types/AiMemoryRef';
import type { AiMemoryScope } from '../lib/ipc/types/AiMemoryScope';
import type { AiMemoryStatus } from '../lib/ipc/types/AiMemoryStatus';
import type { AiModel } from '../lib/ipc/types/AiModel';
import type { AiModelList } from '../lib/ipc/types/AiModelList';
import type { AiModelRef } from '../lib/ipc/types/AiModelRef';
import type { AiOpenrouterHosts } from '../lib/ipc/types/AiOpenrouterHosts';
import type { AiOpenrouterRoute } from '../lib/ipc/types/AiOpenrouterRoute';
import type { AiOverview } from '../lib/ipc/types/AiOverview';
import type { AiProviderId } from '../lib/ipc/types/AiProviderId';
import type { AiProviderStatus } from '../lib/ipc/types/AiProviderStatus';
import type { AiSend } from '../lib/ipc/types/AiSend';
import type { AiSettingsPatch } from '../lib/ipc/types/AiSettingsPatch';
import type { AiSignedOut } from '../lib/ipc/types/AiSignedOut';
import type { AiSigninResult } from '../lib/ipc/types/AiSigninResult';
import type { AiTestResult } from '../lib/ipc/types/AiTestResult';
import type { SceneMemory } from '../lib/ipc/types/SceneMemory';
import { hashBody, isoLocal, MOCKUP_SCENE, type AiProjectView, type MockBackend } from './mock-backend';
import { AI_TAG, OLLAMA_CTX_CAP, codexCandidates, placeItems, stripComments, unmarkBody, type AiCodexCandidate, type AiPlaceItem, type AiRange, type AiTask, type AiTaskKind, type TaskEntry } from './mock-ai-tasks';
import type { AiMockEmit, AiMockFactory, AiMockInstance } from './mock-ai-seam';
import { estimateOf as taskEstimateOf, planTask, runPlan, type Answer, type TaskBook } from './mock-ai-run';
import { tokens } from './mock-ai-tokens';
import { SEED_NAMES } from './mock-ai-seed';

const AI_PROVIDER_IDS: AiProviderId[] = ['anthropic', 'openai', 'gemini', 'openrouter', 'chatgpt', 'ollama', 'custom'];
const NAMES: Record<AiProviderId, string> = { anthropic: 'Anthropic', openai: 'OpenAI', gemini: 'Gemini', openrouter: 'OpenRouter', chatgpt: 'ChatGPT', ollama: 'Ollama', custom: 'Your own endpoint' };
const MOCK_ENDPOINT = { name: 'Studio server', baseUrl: 'http://127.0.0.1:1234/v1', format: 'openai_chat' as AiEndpointFormat };
const MOCK_MCP_EXE = 'C:\\Program Files\\kalem\\kalem-mcp.exe';
const DEFAULT_OLLAMA = 'http://127.0.0.1:11434';
const SCENES_DIR = '.kalem/ai/scenes/';
const PRICES: Record<string, { usd_in: number; usd_out: number }> = { 'anthropic:anthropic-large': { usd_in: 3, usd_out: 15 } };
const STOPPING: AiFailure[] = ['no_credentials', 'auth_failed', 'signin_expired', 'plan_usage_disabled', 'not_eligible', 'usage_limit', 'consent_required', 'not_available_yet', 'out_of_room', 'no_route', 'endpoint_not_found'];
const STALE_HASH = 'stale0000000000';
export { SEED_CANDIDATES } from './mock-ai-seed';
export const M9B_COMMANDS = ['ai_task_estimate', 'ai_task_run', 'ai_task_cancel', 'ai_place', 'ai_resolve', 'ai_commit', 'ai_unmark', 'ai_codex_candidates', 'ai_codex_dismiss'] as const;
export const AI_TASK_PROGRESS = 'kalem://ai-task-progress';
export const DISMISSED_FILE = '.kalem/ai/codex-dismissed.json';
const M9A_SENDS: AiSend[] = ['scene_titles', 'scene_text', 'codex_entries'];
const PROMPTS = import.meta.glob('../../src-tauri/resources/ai/*-prompt.v1.txt', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
export const promptOf = (kind: AiTaskKind): string => PROMPTS[`../../src-tauri/resources/ai/${kind}-prompt.v1.txt`] ?? `(${kind} prompt)`;
export const hasPrompt = (kind: AiTaskKind): boolean => `../../src-tauri/resources/ai/${kind}-prompt.v1.txt` in PROMPTS;

export { tokens };

const J = JSON.stringify;
const toml = (s: string) => (/['\u0000-\u001f]/.test(s) ? J(s) : `'${s}'`);

export function mcpSnippets(exe: string, project: string | null): Pick<AiMcpInfo, 'claude_desktop' | 'claude_code' | 'codex'> {
  const proj = project ?? '<project folder>';
  const q = (s: string) => `"${s.replace(/"/g, '\\"')}"`;
  return {
    claude_desktop: `{\n  "mcpServers": {\n    "kalem": {\n      "command": ${J(exe)},\n      "args": [${J(proj)}]\n    }\n  }\n}`,
    claude_code: `claude mcp add kalem -- ${q(exe)} ${q(proj)}`,
    codex: `[mcp_servers.kalem]\ncommand = ${toml(exe)}\nargs = [${toml(proj)}]`,
  };
}

export function memoryFileText(m: SceneMemory): string {
  const o = { v: m.v, id: m.id, hash: m.hash, provider: m.provider, model: m.model, built: m.built, summary: m.summary, who: m.who, where: m.where, when: m.when, changes: m.changes, entries: m.entries, tokens: m.tokens };
  return JSON.stringify(o, null, 2) + '\n';
}

export const sceneHash = (s: { title: string; body: string }) => hashBody(`${s.title}\n${s.body}`);

const stripMarks = (s: string) =>
  s
    .replace(/\[\^[^\]]*\]/g, '')
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/(\*\*|__|\*|_|`|~~|==|^#+\s*|^>\s*)/gm, '')
    .replace(/\s+/g, ' ')
    .trim();

export function firstSentence(body: string): string {
  const text = stripMarks(body.replace(/\r\n/g, '\n'));
  const m = /^(.*?[.!?。])(\s|$)/.exec(text);
  const sentence = (m ? m[1] : text).trim();
  return sentence.split(/\s+/).slice(0, 80).join(' ');
}

const WS = '\\t\\n\\v\\f\\r \\u0085\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000';
const isWs = (ch: string) => new RegExp(`^[${WS}]$`, 'u').test(ch);
const TRIM = new RegExp(`^[${WS}]+|[${WS}]+$`, 'gu');
const TRIM_END = new RegExp(`[${WS}]+$`, 'u');
const trimWs = (s: string) => s.replace(TRIM, '');

const SUMMARY_MAX = 1000;
const SUMMARY_WORD_SLACK = SUMMARY_MAX / 5;

function cutSummary(s: string): string {
  const chars = [...trimWs(s)];
  if (chars.length <= SUMMARY_MAX) return chars.join('');
  let head = chars.slice(0, SUMMARY_MAX);
  if (!isWs(chars[SUMMARY_MAX])) {
    let i = head.length - 1;
    while (i >= 0 && !isWs(head[i])) i--;
    if (i >= 0 && head.length - i <= SUMMARY_WORD_SLACK) head = head.slice(0, i);
  }
  return head.join('').replace(TRIM_END, '');
}

export interface MemScene {
  id: string;
  title: string;
  body: string;
}

export interface MemEntry {
  id: string;
  kind: string;
  title: string;
  aliases: string[];
  summary?: string;
  body?: string;
}

export function sharedBlockOf(entries: MemEntry[]): string {
  return [...entries]
    .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
    .map((e) => `${e.id}\t${e.kind}\t${e.title}\t${e.aliases.join('; ')}\n`)
    .join('');
}

export const sceneInputOf = (s: MemScene) => `Scene id: ${s.id}\nTitle: ${s.title}\n\n${stripComments(s.body)}`;

export const INSTRUCTION_TOKENS = tokens(memoryPrompt);

function parseFile(text: string | undefined): SceneMemory | null {
  if (text === undefined) return null;
  try {
    const m = JSON.parse(text) as SceneMemory;
    return m && typeof m === 'object' && typeof m.hash === 'string' ? m : null;
  } catch {
    return null;
  }
}

function sceneStateOf(scene: MemScene, fileText: string | undefined): 'built' | 'stale' | 'missing' {
  const m = parseFile(fileText);
  if (!m || m.v !== 1 || m.id !== scene.id) return 'missing';
  return m.hash === sceneHash(scene) ? 'built' : 'stale';
}

export function statusOf(scenes: MemScene[], files: Record<string, string | undefined>): AiMemoryStatus {
  const states = scenes.map((s) => sceneStateOf(s, files[s.id]));
  let newest: SceneMemory | null = null;
  for (const s of scenes) {
    const m = parseFile(files[s.id]);
    if (m && m.v === 1 && m.id === s.id && (!newest || Date.parse(m.built) > Date.parse(newest.built))) newest = m;
  }
  return {
    scenes: scenes.length,
    built: states.filter((x) => x === 'built').length,
    changed: 0,
    stale: states.filter((x) => x === 'stale').length,
    missing: states.filter((x) => x === 'missing').length,
    model: newest ? { provider: newest.provider, model: newest.model } : null,
    built_at: newest ? newest.built : null,
  };
}

export function estimateOf(a: {
  scenes: MemScene[];
  entries: MemEntry[];
  logline: string | null;
  synopsis: string | null;
  files: Record<string, string | undefined>;
  model: AiModelRef;
  scope: AiMemoryScope;
  context: number;
  price: [number, number] | null;
  cloud: boolean;
  consentNeeded: boolean;
}): AiMemoryEstimate {
  const list = a.scenes.filter((s) => a.scope === 'all' || sceneStateOf(s, a.files[s.id]) !== 'built');
  const shared = tokens(sharedBlockOf(a.entries));
  const input = list.reduce((n, s) => n + INSTRUCTION_TOKENS + shared + tokens(sceneInputOf(s)), 0);
  const output = 300 * list.length;
  let book = tokens(a.logline ?? '') + tokens(a.synopsis ?? '');
  for (const s of a.scenes) book += tokens(s.title) + tokens(s.body);
  for (const e of a.entries) book += tokens(e.title) + e.aliases.reduce((n, x) => n + tokens(x), 0) + tokens(e.summary ?? '') + tokens(e.body ?? '');
  const sends: AiSend[] = ['scene_titles', 'scene_text', 'codex_entries'];
  if (a.entries.some((e) => e.kind === 'lore')) sends.push('lore_entries');
  return {
    model: { ...a.model },
    scope: a.scope,
    scenes: list.length,
    fresh: a.scenes.length - list.length,
    input_tokens: input,
    output_tokens: output,
    book_tokens: book,
    context: a.context,
    fits: book + 8000 <= a.context,
    cost_usd: a.price ? (input * a.price[0] + output * a.price[1]) / 1e6 : null,
    cloud: a.cloud,
    consent_needed: a.consentNeeded,
    sends,
  };
}

interface MemoryInputs {
  scene: MemScene;
  entries: MemEntry[];
  mentions: string[];
  provider: AiProviderId;
  model: string;
  built: string;
  tokens: { input: number; output: number; cached: number };
}

const asList = (v: unknown): unknown[] => (Array.isArray(v) ? v : typeof v === 'string' ? [v] : []);

function memoryFromObject(o: unknown, a: MemoryInputs): SceneMemory | null {
  if (!o || typeof o !== 'object' || Array.isArray(o)) return null;
  const r = o as Record<string, unknown>;
  if (typeof r.summary !== 'string' || !cutSummary(r.summary)) return null;
  const known = new Set(a.entries.map((e) => e.id));
  const key = (t: string) => trimWs(t).normalize('NFC').toLowerCase();
  const byName = new Map<string, string>();
  for (const e of a.entries) for (const n of [e.title, ...e.aliases]) if (!byName.has(key(n))) byName.set(key(n), e.id);
  const refs = (v: unknown): AiMemoryRef[] => {
    const out: AiMemoryRef[] = [];
    const seen = new Set<string>();
    for (const x of asList(v)) {
      if (typeof x !== 'string' || !trimWs(x)) continue;
      const t = trimWs(x);
      const id = known.has(t) ? t : byName.get(key(t));
      const ref: AiMemoryRef = id ? { id } : { name: t };
      const k = id ? `id:${id}` : `name:${key(t)}`;
      if (!seen.has(k)) {
        seen.add(k);
        out.push(ref);
      }
    }
    return out;
  };
  const who = refs(r.who);
  const where = refs(r.where);
  const when = typeof r.when === 'string' && trimWs(r.when) ? trimWs(r.when) : null;
  const changes = asList(r.changes).flatMap((x) => (typeof x === 'string' && trimWs(x) ? [trimWs(x)] : []));
  const ids = [...who, ...where].flatMap((x) => (x.id ? [x.id] : []));
  return {
    v: 1,
    id: a.scene.id,
    hash: sceneHash(a.scene),
    provider: a.provider,
    model: a.model,
    built: a.built,
    summary: cutSummary(r.summary),
    who,
    where,
    when,
    changes,
    entries: [...new Set([...a.mentions, ...ids])].sort(),
    tokens: { ...a.tokens },
  };
}

export function memoryFromReply(text: string, a: MemoryInputs): SceneMemory | null {
  const from = text.indexOf('{');
  const to = text.lastIndexOf('}');
  if (from < 0 || to < from) return null;
  let o: unknown;
  try {
    o = JSON.parse(text.slice(from, to + 1));
  } catch {
    return null;
  }
  return memoryFromObject(o, a);
}

interface Reply {
  text?: string;
  failure?: AiFailure;
  detail?: string | null;
  hold?: boolean;
}

interface Req {
  provider: AiProviderId;
  model: string;
  kind: 'test' | 'models' | 'memory' | 'signin' | 'task' | 'hosts';
  sceneId?: string;
  text?: string;
  task?: AiTaskKind;
  shared?: string;
  instructions?: string;
  maxOutput?: number | null;
}

interface State {
  keys: AiProviderId[];
  chatgpt: { signedIn: boolean; account: string | null; planUsage: boolean; clientId: string | null };
  settings: { model: AiModelRef | null; ollamaEndpoint: string; keepFresh: boolean; custom: AiCustomModel[]; openrouter: AiOpenrouterRoute; endpoint?: MockEndpoint | null };
  consents: Record<string, AiProviderId[]>;
  available: boolean;
  mcpExists: boolean;
  requests: Req[];
  replies: Reply[];
  modelOverrides: Record<string, AiModel[] | { failure: AiFailure }>;
  outcomes: Record<string, string>;
  revokeFails: boolean;
  holdBuild: number | null;
  sceneMs: number;
  skipped?: string[];
  consentSends?: Record<string, Partial<Record<AiProviderId, AiSend[]>>>;
  holdTask?: number | null;
  hostsFailure?: AiFailure | null;
}

interface MockEndpoint {
  id: string;
  name: string;
  baseUrl: string;
  format: string;
}

const OPENROUTER_HOSTS = [
  { host: 'deepinfra', label: 'DeepInfra', zdr: true },
  { host: 'deepseek', label: 'DeepSeek', zdr: false },
  { host: 'together', label: 'Together', zdr: true },
];

const fresh = (): State => ({
  keys: [],
  chatgpt: { signedIn: false, account: null, planUsage: false, clientId: null },
  settings: { model: null, ollamaEndpoint: DEFAULT_OLLAMA, keepFresh: false, custom: [], openrouter: { private: true, pin: null } },
  consents: {},
  available: true,
  mcpExists: true,
  requests: [],
  replies: [],
  modelOverrides: {},
  outcomes: {},
  revokeFails: false,
  holdBuild: null,
  sceneMs: 0,
});

const fail = (kind: string, message: string) => ({ kind, message });
const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v)) as T;

function isLoopback(endpoint: string): boolean {
  try {
    const h = new URL(endpoint).hostname;
    return h === '127.0.0.1' || h === '[::1]' || h === '::1' || h === 'localhost';
  } catch {
    return false;
  }
}

const ENDPOINT = /^https?:\/\/(\[[0-9a-fA-F:]+\]|[A-Za-z0-9._-]+)(:\d{1,5})?$/;

export const createAiMock: AiMockFactory = (backend: MockBackend, emit: AiMockEmit): AiMockInstance => {
  const st = (): State => (backend.aiState ??= fresh()) as State;
  const secrets = new Map<AiProviderId, string>();
  let release: (() => void)[] = [];
  const cancelled = new Set<number>();
  const signinCancel = new Map<number, () => void>();
  let building: number | null = null;

  const hold = () => new Promise<void>((r) => release.push(r));

  function aiView(): (AiProjectView & { complete: boolean }) | null {
    const v = backend.aiView();
    if (!v) return null;
    const skip = new Set(st().skipped ?? []);
    if (!skip.size) return { ...v, complete: true };
    return { ...v, scenes: v.scenes.filter((x) => !skip.has(x.id)), knownIds: new Set([...v.knownIds].filter((id) => !skip.has(id))), complete: false };
  }

  function openSample(): AiProjectView | null {
    const root = [...backend.projects.keys()][0];
    const prev = backend.open;
    backend.open = backend.projects.get(root) ?? null;
    const v = backend.aiView();
    backend.open = prev;
    return v;
  }

  function seedMemory(view: AiProjectView): void {
    const shared = sharedBlock(view);
    const skipFirstOfChapter2 = view.scenes.findIndex((s) => s.title === 'Cap Pos');
    view.scenes.forEach((s, i) => {
      if (i === skipFirstOfChapter2) return;
      const m = defaultMemory(view, s, 'ollama', 'llama3.2', backend.now);
      m.tokens = { input: sceneInput(shared, s), output: 80, cached: 0 };
      const names = SEED_NAMES[s.title];
      if (names) {
        m.who.push(...names.who.map((name) => ({ name })));
        m.where.push(...names.where.map((name) => ({ name })));
      }
      if (s.title === MOCKUP_SCENE) m.hash = STALE_HASH;
      view.files[SCENES_DIR + s.id + '.json'] = memoryFileText(m);
    });
  }

  const loopback = () => isLoopback(st().settings.ollamaEndpoint);
  const ep = (): MockEndpoint | null => st().settings.endpoint ?? null;
  const epFormat = (): AiEndpointFormat | null => {
    const f = ep()?.format;
    return f === 'openai_chat' || f === 'anthropic_messages' ? f : null;
  };
  const cloud = (p: AiProviderId) => (p === 'ollama' ? !loopback() : p === 'custom' ? !ep() || !isLoopbackUrl(ep()!.baseUrl) : true);
  const hasKey = (p: AiProviderId) => st().keys.includes(p);
  const connected = (p: AiProviderId) => (p === 'ollama' ? true : p === 'chatgpt' ? st().chatgpt.signedIn : p === 'custom' ? !!ep() : hasKey(p));

  function status(p: AiProviderId): AiProviderStatus {
    const s = st();
    const base: AiProviderStatus = {
      id: p,
      cloud: cloud(p),
      connected: p === 'chatgpt' ? s.chatgpt.signedIn && s.available : connected(p),
      account: p === 'chatgpt' && s.chatgpt.signedIn ? s.chatgpt.account : null,
      plan_usage: p === 'chatgpt' && s.chatgpt.signedIn ? s.chatgpt.planUsage : null,
      available: p === 'chatgpt' ? s.available : true,
      endpoint: p === 'ollama' ? s.settings.ollamaEndpoint : null,
    };
    const e = ep();
    if (p !== 'custom' || !e) return base;
    const format = epFormat();
    return {
      ...base,
      available: !!format,
      endpoint: e.baseUrl,
      name: e.name,
      ...(format ? { format, request_url: requestUrl(format, apiBase(format, e.baseUrl)) } : {}),
      key_saved: hasKey('custom'),
    };
  }

  const overview = (): AiOverview => {
    const s = st();
    return {
      providers: AI_PROVIDER_IDS.map(status),
      model: s.settings.model ? { ...s.settings.model } : null,
      keep_fresh: s.settings.keepFresh,
      custom: clone(s.settings.custom),
      openrouter: clone(s.settings.openrouter),
    };
  };

  function requireProvider(v: unknown): AiProviderId {
    if (!AI_PROVIDER_IDS.includes(v as AiProviderId)) throw fail('invalid', `unknown provider ${String(v)}`);
    return v as AiProviderId;
  }

  function setKey(p: AiProviderId, key: string): void {
    secrets.set(p, key);
    if (!st().keys.includes(p)) st().keys.push(p);
  }

  function forgetKey(p: AiProviderId): void {
    secrets.delete(p);
    st().keys = st().keys.filter((x) => x !== p);
  }

  function revokeEverywhere(p: AiProviderId): void {
    const s = st();
    for (const [id, list] of Object.entries(s.consents)) {
      s.consents[id] = list.filter((x) => x !== p);
      if (!s.consents[id].length) delete s.consents[id];
    }
    for (const m of Object.values(s.consentSends ?? {})) delete m[p];
  }

  const originOf = (url: string): string => {
    const u = new URL(url);
    return `${u.protocol}//${u.host}`;
  };

  function setEndpoint(input: AiEndpointInput): void {
    const name = input.name.trim();
    if (!name || [...name].length > 40 || /[\p{Cc}\p{Cf}]/u.test(name)) throw fail('invalid', 'the name is 1–40 characters');
    const url = normalize(input.base_url);
    if (!url) throw fail('invalid', 'the base URL must be http(s)://host[:port][/path]');
    const s = st().settings;
    const was = s.endpoint ?? null;
    if (!was) {
      revokeEverywhere('custom');
      s.endpoint = { id: Math.random().toString(16).slice(2, 10).padEnd(8, '0'), name, baseUrl: url, format: input.format };
      return;
    }
    if (was.baseUrl !== url || was.format !== input.format) revokeEverywhere('custom');
    let id = was.id;
    if (originOf(was.baseUrl) !== originOf(url)) {
      forgetKey('custom');
      id = Math.random().toString(16).slice(2, 10).padEnd(8, '0');
    }
    s.endpoint = { id, name, baseUrl: url, format: input.format };
  }

  function removeEndpoint(): void {
    const s = st().settings;
    s.endpoint = null;
    forgetKey('custom');
    if (s.model?.provider === 'custom') s.model = null;
    s.custom = s.custom.filter((c) => c.provider !== 'custom');
    revokeEverywhere('custom');
  }

  function settingsSet(patch: AiSettingsPatch): AiOverview {
    const s = st().settings;
    if (patch.ollama_endpoint !== undefined && !ENDPOINT.test(patch.ollama_endpoint)) throw fail('invalid', 'the endpoint must be http(s)://host[:port]');
    if (patch.add_custom && !patch.add_custom.id.trim()) throw fail('invalid', 'a model id is needed');
    const ctx = patch.add_custom?.context;
    if (ctx !== undefined && ctx !== null && !(Number.isInteger(ctx) && ctx >= 1024 && ctx <= 10_000_000)) throw fail('invalid', "a custom model's context is 1,024–10,000,000");
    if (patch.set_endpoint && patch.remove_endpoint) throw fail('invalid', "set_endpoint and remove_endpoint can't go together");
    if (patch.set_endpoint) setEndpoint(patch.set_endpoint);
    if (patch.remove_endpoint) removeEndpoint();
    if (patch.model) s.model = { provider: patch.model.provider, model: patch.model.model };
    if (patch.ollama_endpoint !== undefined) {
      if (patch.ollama_endpoint.toLowerCase() !== s.ollamaEndpoint.toLowerCase()) revokeEverywhere('ollama');
      s.ollamaEndpoint = patch.ollama_endpoint;
    }
    if (patch.keep_fresh !== undefined) s.keepFresh = patch.keep_fresh;
    if (patch.add_custom) {
      const c = { provider: patch.add_custom.provider, id: patch.add_custom.id.trim(), context: patch.add_custom.context ?? null };
      s.custom = [...s.custom.filter((x) => !(x.provider === c.provider && x.id === c.id)), c];
    }
    if (patch.remove_custom) s.custom = s.custom.filter((x) => !(x.provider === patch.remove_custom!.provider && x.id === patch.remove_custom!.model));
    if (patch.openrouter) s.openrouter = clone(patch.openrouter);
    return overview();
  }

  function defaultModels(p: AiProviderId, source: 'provider' | 'catalogue'): AiModel[] {
    if (p === 'chatgpt') return [{ id: 'gpt-mock', label: 'GPT (mock)', context: 128000, source }];
    if (p === 'ollama') return [{ id: 'llama3.2', label: 'llama3.2', context: 8192, source }];
    if (p === 'custom') return source === 'catalogue' ? [] : [{ id: 'local-model', label: 'local-model', context: null, source }];
    return [
      { id: `${p}-small`, label: `${NAMES[p]} small (mock)`, context: 32000, source },
      { id: `${p}-large`, label: `${NAMES[p]} large (mock)`, context: 200000, source },
    ];
  }

  function customRows(p: AiProviderId, listed: AiModel[]): AiModel[] {
    return st()
      .settings.custom.filter((c) => c.provider === p && !listed.some((m) => m.id === c.id))
      .map((c) => ({ id: c.id, label: c.id, context: c.context, source: 'custom' as const }));
  }

  function modelList(p: AiProviderId): AiModelList {
    const o = st().modelOverrides[p];
    let models: AiModel[];
    let failure: AiFailure | null = null;
    if (o && !Array.isArray(o)) {
      failure = o.failure;
      models = defaultModels(p, 'catalogue');
    } else if (p === 'custom' && ep() && !epFormat()) {
      failure = 'not_available_yet';
      models = [];
    } else if (!connected(p) && p !== 'ollama') {
      failure = 'no_credentials';
      models = defaultModels(p, 'catalogue');
    } else models = o ? clone(o) : defaultModels(p, 'provider');
    return { provider: p, models: [...models, ...customRows(p, models)], failure };
  }

  function contextOf(m: AiModelRef): number {
    const row = modelList(m.provider).models.find((x) => x.id === m.model);
    return row?.context ?? (m.provider === 'custom' && !cloud('custom') ? 8192 : 32000);
  }

  function projectId(): string {
    const v = aiView();
    if (!v) throw fail('no_project', 'no project is open');
    return v.id;
  }

  function consent(p: AiProviderId): AiConsent {
    const granted = st().consents[projectId()] ?? [];
    return { provider: p, needed: cloud(p) && !granted.includes(p), granted: [...granted] };
  }

  const memPath = (id: string) => SCENES_DIR + id + '.json';

  const readMemory = (view: AiProjectView, id: string): SceneMemory | null => parseFile(view.files[memPath(id)]);
  const filesOf = (view: AiProjectView) => Object.fromEntries(view.scenes.map((x) => [x.id, view.files[memPath(x.id)]]));
  const memoryStatus = (view: AiProjectView): AiMemoryStatus => statusOf(view.scenes, filesOf(view));

  const sharedBlock = (view: AiProjectView) => sharedBlockOf(view.entries);
  const sceneText = sceneInputOf;
  const sceneInput = (shared: string, x: MemScene) => INSTRUCTION_TOKENS + tokens(shared) + tokens(sceneInputOf(x));

  const targets = (view: AiProjectView, scope: AiMemoryScope) => {
    const files = filesOf(view);
    return view.scenes.filter((x) => scope === 'all' || sceneStateOf(x, files[x.id]) !== 'built');
  };

  function estimate(model: AiModelRef, scope: AiMemoryScope): AiMemoryEstimate {
    const view = aiView();
    if (!view) throw fail('no_project', 'no project is open');
    const price = PRICES[`${model.provider}:${model.model}`];
    const isCloud = cloud(model.provider);
    return estimateOf({
      scenes: view.scenes,
      entries: view.entries,
      logline: view.logline,
      synopsis: view.synopsis,
      files: filesOf(view),
      model,
      scope,
      context: contextOf(model),
      price: price ? [price.usd_in, price.usd_out] : null,
      cloud: isCloud,
      consentNeeded: missingSends(view, model.provider, memorySends(view)).length > 0,
    });
  }

  const inputsOf = (view: AiProjectView, x: MemScene, ref: AiModelRef, now: number): Parameters<typeof memoryFromObject>[1] => ({
    scene: x,
    entries: view.entries,
    mentions: view.mentionsOf(x.id),
    provider: ref.provider,
    model: ref.model,
    built: isoLocal(now, backend.tzOffsetMin),
    tokens: { input: 0, output: 0, cached: 0 },
  });

  function defaultMemory(view: AiProjectView, x: MemScene, provider: AiProviderId, model: string, now: number): SceneMemory {
    const ment = view.mentionsOf(x.id);
    const kind = (id: string) => view.entries.find((e) => e.id === id)?.kind;
    const reply = { summary: firstSentence(x.body) || x.title || x.id, who: ment.filter((id) => kind(id) === 'character').sort(), where: ment.filter((id) => kind(id) === 'place').sort() };
    return memoryFromObject(reply, inputsOf(view, x, { provider, model }, now))!;
  }

  function credentialFailure(p: AiProviderId): AiFailure | null {
    if (p === 'chatgpt') {
      if (!st().available) return 'not_available_yet';
      if (!st().chatgpt.signedIn) return 'no_credentials';
      return st().chatgpt.planUsage ? null : 'plan_usage_disabled';
    }
    if (p === 'custom' && ep() && !epFormat()) return 'not_available_yet';
    return connected(p) ? null : 'no_credentials';
  }

  async function build(model: AiModelRef, scope: AiMemoryScope, job: number): Promise<AiMemoryBuilt> {
    const view = aiView();
    if (!view) throw fail('no_project', 'no project is open');
    if (building !== null) throw fail('busy', 'a memory build is already running');
    const empty = (stopped: AiFailure | null, freshN = 0): AiMemoryBuilt => ({ built: 0, fresh: freshN, failed: [], stopped, cancelled: false, input_tokens: 0, output_tokens: 0, cached_tokens: 0, status: memoryStatus(view) });
    const list = targets(view, scope);
    const freshN = view.scenes.length - list.length;
    const needed = missingSends(view, model.provider, memorySends(view)).length > 0;
    if (needed) return empty('consent_required', freshN);
    const cf = credentialFailure(model.provider);
    if (cf) return empty(cf, freshN);
    building = job;
    cancelled.delete(job);
    const shared = sharedBlock(view);
    const failed: AiMemoryFailed[] = [];
    let builtN = 0;
    let stopped: AiFailure | null = null;
    let wasCancelled = false;
    let tin = 0;
    let tout = 0;
    let i = 0;
    try {
      for (; i < list.length; i++) {
        if (cancelled.has(job)) {
          wasCancelled = true;
          break;
        }
        emit(AI_MEMORY_PROGRESS, { job, done: i, total: list.length, id: list[i].id });
        if (st().holdBuild === i) {
          st().holdBuild = null;
          await hold();
          if (cancelled.has(job)) {
            wasCancelled = true;
            break;
          }
        }
        const s = list[i];
        if (st().sceneMs) await new Promise((r) => setTimeout(r, st().sceneMs));
        const input = sceneText(s);
        st().requests.push({ provider: model.provider, model: model.model, kind: 'memory', sceneId: s.id, text: input });
        backend.onChange();
        const reply = st().replies.shift();
        if (reply?.failure) {
          if (STOPPING.includes(reply.failure)) {
            stopped = reply.failure;
            break;
          }
          failed.push({ id: s.id, failure: reply.failure });
          continue;
        }
        const mem = reply?.text !== undefined ? memoryFromReply(reply.text, inputsOf(view, s, model, backend.now)) : defaultMemory(view, s, model.provider, model.model, backend.now);
        if (!mem) {
          failed.push({ id: s.id, failure: 'bad_response' });
          continue;
        }
        if (reply?.text === undefined) {
          mem.provider = model.provider;
          mem.model = model.model;
        }
        const tIn = sceneInput(shared, s);
        const tOut = reply?.text !== undefined ? tokens(reply.text) : 80;
        mem.tokens = { input: tIn, output: tOut, cached: 0 };
        tin += tIn;
        tout += tOut;
        view.files[memPath(s.id)] = memoryFileText(mem);
        builtN++;
      }
      if (st().holdBuild === list.length && !wasCancelled && !stopped) {
        st().holdBuild = null;
        await hold();
      }
      emit(AI_MEMORY_PROGRESS, { job, done: wasCancelled || stopped ? i : list.length, total: list.length, id: null });
      const end = aiView();
      if (view.complete && end?.complete && end.id === view.id) {
        for (const path of Object.keys(view.files)) {
          const m = /^\.kalem\/ai\/scenes\/([A-Za-z0-9_-]+)\.json$/.exec(path);
          if (m && !view.knownIds.has(m[1]) && !end.knownIds.has(m[1])) delete view.files[path];
        }
      }
    } finally {
      building = null;
      cancelled.delete(job);
    }
    return { built: builtN, fresh: freshN, failed, stopped, cancelled: wasCancelled, input_tokens: tin, output_tokens: tout, cached_tokens: 0, status: memoryStatus(view) };
  }

  function covered(view: AiProjectView, p: AiProviderId): AiSend[] {
    const s = st();
    const kinds = s.consentSends?.[view.id]?.[p];
    if (kinds) return [...kinds];
    if (!(s.consents[view.id] ?? []).includes(p)) return [];
    return view.entries.some((e) => e.kind === 'lore') ? [...M9A_SENDS, 'lore_entries'] : [...M9A_SENDS];
  }
  const missingSends = (view: AiProjectView, p: AiProviderId, sends: AiSend[]): AiSend[] => {
    if (!cloud(p)) return [];
    const have = covered(view, p);
    return sends.filter((k) => !have.includes(k));
  };
  const memorySends = (view: AiProjectView): AiSend[] => (view.entries.some((e) => e.kind === 'lore') ? [...M9A_SENDS, 'lore_entries'] : [...M9A_SENDS]);

  let taskJob: number | null = null;
  let taskRelease: (() => void) | null = null;
  const taskCancelled = new Set<number>();
  const earlyCancel = new Map<number, number>();
  const EARLY_CANCEL_MS = 60_000;

  const taskEntries = (view: AiProjectView): TaskEntry[] =>
    view.entries.map((e) => ({ id: e.id, kind: e.kind, title: e.title, aliases: e.allAliases ?? e.aliases.map((text) => ({ text, disabled: false })), fields: e.fields ?? [], summary: e.summary, body: e.body }));
  const sceneOf = (view: AiProjectView, id: string) => view.scenes.find((x) => x.id === id);
  const folderOf = (view: AiProjectView, id: string) => view.folders?.find((x) => x.id === id);
  const scenesUnder = (view: AiProjectView, id: string): string[] => {
    const f = folderOf(view, id);
    if (!f) return [];
    return f.children.flatMap((c) => (sceneOf(view, c) ? [c] : scenesUnder(view, c)));
  };
  const freshMemory = (view: AiProjectView, s: MemScene): SceneMemory | null => {
    const text = view.files[memPath(s.id)];
    return sceneStateOf(s, text) === 'built' ? readMemory(view, s.id) : null;
  };
  const anyMemory = (view: AiProjectView, s: MemScene): SceneMemory | null => (sceneStateOf(s, view.files[memPath(s.id)]) === 'missing' ? null : readMemory(view, s.id));
  const dismissedOf = (view: AiProjectView): string[] => {
    try {
      const d = JSON.parse(view.files[DISMISSED_FILE] ?? '') as { names?: unknown };
      return Array.isArray(d.names) ? d.names.filter((x): x is string => typeof x === 'string') : [];
    } catch {
      return [];
    }
  };
  const candidatesOf = (view: AiProjectView): AiCodexCandidate[] =>
    codexCandidates(view.scenes.map((x) => ({ id: x.id, body: x.body, memory: anyMemory(view, x) })), taskEntries(view), dismissedOf(view));

  function bookOf(view: AiProjectView): TaskBook {
    const isScene = new Set(view.scenes.map((s) => s.id));
    const fresh = new Map<string, SceneMemory>();
    const all = new Map<string, SceneMemory>();
    for (const s of view.scenes) {
      const m = anyMemory(view, s);
      if (!m) continue;
      all.set(s.id, m);
      if (freshMemory(view, s)) fresh.set(s.id, m);
    }
    return {
      title: view.title,
      logline: view.logline || null,
      synopsis: view.synopsis || null,
      scenes: view.scenes.map((s) => ({ id: s.id, title: s.title, body: s.body, synopsis: s.synopsis ?? null })),
      entries: taskEntries(view),
      folders: (view.folders ?? []).map((f) => ({ id: f.id, title: f.title, synopsis: f.synopsis, children: f.children.map((c) => (isScene.has(c) ? { scene: c } : { folder: c })) })),
      fresh,
      all,
      dismissed: dismissedOf(view),
    };
  }

  const ctxOf = (m: AiModelRef) => (m.provider === 'ollama' ? Math.min(contextOf(m), OLLAMA_CTX_CAP) : contextOf(m));
  const planOf = (view: AiProjectView, model: AiModelRef, task: AiTask) => planTask(bookOf(view), task, { prompt: promptOf, hash: hashBody, context: ctxOf(model) });

  function taskEstimate(model: AiModelRef, task: AiTask) {
    const view = aiView();
    if (!view) throw fail('no_project', 'no project is open');
    const p = planOf(view, model, task);
    const price = PRICES[`${model.provider}:${model.model}`];
    return { model: { ...model }, ...taskEstimateOf(p, { context: ctxOf(model), price: price ? [price.usd_in, price.usd_out] : null, cloud: cloud(model.provider), missing: missingSends(view, model.provider, p.sends) }) };
  }

  function defaultReply(kind: AiTaskKind, target: string, view: AiProjectView): string {
    if (kind === 'synopsis') {
      const x = sceneOf(view, target);
      return x ? firstSentence(stripComments(x.body)) || x.title : (folderOf(view, target)?.title ?? 'A chapter.');
    }
    if (kind === 'ask') return 'The scenes don’t say.';
    return '[]';
  }

  async function runTask(model: AiModelRef, task: AiTask, job: number): Promise<Answer> {
    const view = aiView();
    if (!view) throw fail('no_project', 'no project is open');
    if (taskJob !== null) throw fail('busy', 'a task is already running');
    taskJob = job;
    taskCancelled.delete(job);
    const early = earlyCancel.get(job);
    earlyCancel.delete(job);
    if (early !== undefined && Date.now() - early < EARLY_CANCEL_MS) taskCancelled.add(job);
    const wait = async () => {
      st().holdTask = null;
      backend.onChange();
      await new Promise<void>((r) => {
        taskRelease = r;
        release.push(r);
      });
      taskRelease = null;
    };
    try {
      const book = bookOf(view);
      const p = planTask(book, task, { prompt: promptOf, hash: hashBody, context: ctxOf(model) });
      return await runPlan(book, p, {
        missing: (sends) => missingSends(view, model.provider, sends),
        credentials: () => credentialFailure(model.provider),
        context: ctxOf(model),
        cancelled: () => taskCancelled.has(job),
        progress: (done, total, id) => emit(AI_TASK_PROGRESS, { job, done, total, id }),
        send: async (r, i) => {
          if (st().holdTask === i) {
            await wait();
            if (taskCancelled.has(job)) return { failure: 'cancelled' };
          }
          st().requests.push({ provider: model.provider, model: model.model, kind: 'task', task: p.kind, ...(r.target ? { sceneId: r.target } : {}), text: r.input, ...(r.shared !== null ? { shared: r.shared } : {}), instructions: r.instructions, maxOutput: model.provider === 'chatgpt' ? null : r.maxOutput });
          backend.onChange();
          if (st().sceneMs) await new Promise((res) => setTimeout(res, st().sceneMs));
          const reply = st().replies.shift();
          if (i === p.requests.length - 1 && st().holdTask === p.requests.length) await wait();
          if (reply?.failure) return { failure: reply.failure, detail: reply.detail ?? null };
          return { text: reply?.text ?? defaultReply(p.kind, r.target, view) };
        },
      });
    } finally {
      taskJob = null;
      taskCancelled.delete(job);
    }
  }

  function place(doc: string, baseHash: string, items: AiPlaceItem[], title: string, range: AiRange | null) {
    const view = aiView();
    if (!view) throw fail('no_project', 'no project is open');
    const n = backend.docBody(doc);
    if (n === null) throw fail('not_found', `not found: ${doc}`);
    if (hashBody(n) !== baseHash) throw fail('conflict', 'the scene changed since it was read');
    const r = placeItems(n, items, AI_TAG, range);
    const any = r.items.some((x) => x.outcome === 'placed');
    const w = any ? backend.applyBody(doc, baseHash, r.body, { origin: 'ai', title }) : { change: null, version: null };
    return { change: w.change, version: w.version, items: r.items };
  }

  function unmark(ids: string[], title: string) {
    const view = aiView();
    if (!view) throw fail('no_project', 'no project is open');
    const docs = [...new Set(ids.flatMap((id) => (sceneOf(view, id) ? [id] : folderOf(view, id) ? scenesUnder(view, id) : [])))];
    const todo = docs.flatMap((id) => {
      const body = backend.docBody(id)!;
      const u = unmarkBody(body);
      return u.removed ? [{ id, body, next: u.body, removed: u.removed }] : [];
    });
    if (!todo.length) return { changes: [], removed: 0, version: null };
    backend.checkpointBeforeApply();
    const changes = todo.map((t) => backend.applyBody(t.id, hashBody(t.body), t.next, null).change!).filter(Boolean);
    const version = backend.commitApply('ai', title);
    return { changes, removed: todo.reduce((n, t) => n + t.removed, 0), version };
  }

  async function dispatch(cmd: string, a: Record<string, unknown>): Promise<unknown> {
    const s = st();
    switch (cmd) {
      case 'ai_overview':
        return overview();
      case 'ai_settings_set':
        return settingsSet((a.patch ?? {}) as AiSettingsPatch);
      case 'ai_key_set': {
        const p = requireProvider(a.provider);
        if (p === 'chatgpt' || p === 'ollama') throw fail('invalid', `${p} has no API key`);
        if (p === 'custom' && !ep()) throw fail('invalid', 'save the endpoint before its key');
        const key = String(a.key ?? '').trim();
        const max = p === 'custom' ? 1280 : 512;
        if (!key || [...key].length > max || /[\s\p{Cc}]/u.test(key)) throw fail('invalid', 'that is not a valid key');
        setKey(p, key);
        return status(p);
      }
      case 'ai_key_clear': {
        const p = requireProvider(a.provider);
        secrets.delete(p);
        s.keys = s.keys.filter((x) => x !== p);
        return status(p);
      }
      case 'ai_signin': {
        const p = requireProvider(a.provider);
        const job = Number(a.job);
        if (p !== 'chatgpt' && p !== 'openrouter') throw fail('invalid', `${p} has no sign-in`);
        if (p === 'chatgpt' && !s.available) return { kind: 'failed', failure: 'not_available_yet', detail: null } satisfies AiSigninResult;
        s.requests.push({ provider: p, model: '', kind: 'signin' });
        let outcome = s.outcomes[p] ?? 'ok';
        delete s.outcomes[p];
        if (outcome === 'hold') {
          backend.onChange();
          outcome = await new Promise<string>((resolve) => {
            release.push(() => resolve('ok'));
            signinCancel.set(job, () => resolve('cancelled'));
          });
          signinCancel.delete(job);
        }
        switch (outcome) {
          case 'ok':
          case 'no_plan':
            if (p === 'chatgpt') s.chatgpt = { signedIn: true, account: 'writer@example.com', planUsage: outcome === 'ok', clientId: 'oaiapp_mock' };
            else setKey('openrouter', 'sk-or-mock');
            return { kind: 'ok', status: status(p) } satisfies AiSigninResult;
          default:
            return { kind: 'failed', failure: outcome as AiFailure, detail: null } satisfies AiSigninResult;
        }
      }
      case 'ai_signin_cancel':
        signinCancel.get(Number(a.job))?.();
        return null;
      case 'ai_signout': {
        const p = requireProvider(a.provider);
        if (p === 'chatgpt') {
          s.chatgpt = { signedIn: false, account: null, planUsage: false, clientId: s.chatgpt.clientId };
          return { status: status(p), revoked: !s.revokeFails } satisfies AiSignedOut;
        }
        secrets.delete(p);
        s.keys = s.keys.filter((x) => x !== p);
        return { status: status(p), revoked: null } satisfies AiSignedOut;
      }
      case 'ai_models': {
        const p = requireProvider(a.provider);
        s.requests.push({ provider: p, model: '', kind: 'models' });
        return modelList(p);
      }
      case 'ai_openrouter_hosts': {
        const model = String(a.model ?? '');
        s.requests.push({ provider: 'openrouter', model, kind: 'hosts' });
        if (s.hostsFailure) return { hosts: [], zdr_known: false, failure: s.hostsFailure } satisfies AiOpenrouterHosts;
        return { hosts: clone(OPENROUTER_HOSTS), zdr_known: true, failure: null } satisfies AiOpenrouterHosts;
      }
      case 'ai_test': {
        const m = a.model as AiModelRef;
        const p = requireProvider(m?.provider);
        s.requests.push({ provider: p, model: m.model, kind: 'test' });
        const cf = credentialFailure(p);
        if (cf) return { kind: 'failed', failure: cf, detail: null } satisfies AiTestResult;
        const r = s.replies.shift();
        if (r?.hold) {
          backend.onChange();
          await hold();
          return { kind: 'ok', model: m.model, ms: 800 } satisfies AiTestResult;
        }
        if (r?.failure) return { kind: 'failed', failure: r.failure, detail: r.detail ?? null } satisfies AiTestResult;
        return { kind: 'ok', model: m.model, ms: 800 } satisfies AiTestResult;
      }
      case 'ai_consent':
        return consent(requireProvider(a.provider));
      case 'ai_consent_grant': {
        const p = requireProvider(a.provider);
        const id = projectId();
        if (cloud(p)) {
          const view = aiView()!;
          const sends = Array.isArray(a.sends) ? (a.sends as AiSend[]) : memorySends(view);
          const before = covered(view, p);
          s.consents[id] = [...new Set([...(s.consents[id] ?? []), p])];
          s.consentSends ??= {};
          s.consentSends[id] = { ...(s.consentSends[id] ?? {}), [p]: [...new Set([...before, ...sends])] };
        }
        return consent(p);
      }
      case 'ai_consent_revoke': {
        const p = requireProvider(a.provider);
        const id = projectId();
        s.consents[id] = (s.consents[id] ?? []).filter((x) => x !== p);
        if (s.consentSends?.[id]) delete s.consentSends[id][p];
        return consent(p);
      }
      case 'ai_memory_status': {
        const v = aiView();
        if (!v) throw fail('no_project', 'no project is open');
        return memoryStatus(v);
      }
      case 'ai_memory_estimate':
        return estimate(a.model as AiModelRef, a.scope as AiMemoryScope);
      case 'ai_memory_build':
        return build(a.model as AiModelRef, a.scope as AiMemoryScope, Number(a.job));
      case 'ai_memory_cancel':
        if (building !== null && building === Number(a.job)) cancelled.add(building);
        return null;
      case 'ai_memory_read': {
        const v = aiView();
        if (!v) throw fail('no_project', 'no project is open');
        return readMemory(v, String(a.id));
      }
      case 'ai_memory_clear': {
        const v = aiView();
        if (!v) throw fail('no_project', 'no project is open');
        if (building !== null) throw fail('busy', 'a memory build is running');
        for (const path of Object.keys(v.files)) if (path.startsWith('.kalem/ai/') && path !== DISMISSED_FILE) delete v.files[path];
        return memoryStatus(v);
      }
      case 'ai_task_estimate':
        return taskEstimate(a.model as AiModelRef, a.task as AiTask);
      case 'ai_task_run':
        return runTask(a.model as AiModelRef, a.task as AiTask, Number(a.job));
      case 'ai_task_cancel':
        if (taskJob !== null && taskJob === Number(a.job)) {
          taskCancelled.add(taskJob);
          taskRelease?.();
        } else {
          for (const [j, at] of earlyCancel) if (Date.now() - at >= EARLY_CANCEL_MS) earlyCancel.delete(j);
          earlyCancel.set(Number(a.job), Date.now());
        }
        return null;
      case 'ai_place':
        return place(String(a.doc), String(a.baseHash ?? a.base_hash), (a.items ?? []) as AiPlaceItem[], String(a.title ?? ''), (a.range ?? null) as AiRange | null);
      case 'ai_resolve': {
        if (!aiView()) throw fail('no_project', 'no project is open');
        const doc = String(a.doc);
        if (backend.docBody(doc) === null) throw fail('not_found', `not found: ${doc}`);
        const w = backend.applyBody(doc, String(a.baseHash ?? a.base_hash), String(a.body), a.accepted ? { origin: 'ai', title: String(a.title ?? '') } : null);
        return { change: w.change, version: w.version };
      }
      case 'ai_commit':
        if (!aiView()) throw fail('no_project', 'no project is open');
        return backend.commitApply('ai', String(a.title ?? ''));
      case 'ai_unmark':
        return unmark((a.ids ?? []) as string[], String(a.title ?? ''));
      case 'ai_codex_candidates': {
        const v = aiView();
        if (!v) throw fail('no_project', 'no project is open');
        return candidatesOf(v);
      }
      case 'ai_codex_dismiss': {
        const v = aiView();
        if (!v) throw fail('no_project', 'no project is open');
        const key = (x: string) => x.trim().normalize('NFC').toLowerCase();
        const names = [...new Set([...dismissedOf(v), ...((a.names ?? []) as string[]).map(key)])].filter(Boolean).sort();
        v.files[DISMISSED_FILE] = JSON.stringify({ v: 1, names }, null, 2) + '\n';
        return null;
      }
      case 'ai_mcp_info': {
        const project = aiView()?.root ?? null;
        return { exe: MOCK_MCP_EXE, exists: s.mcpExists, project, ...mcpSnippets(MOCK_MCP_EXE, project) } satisfies AiMcpInfo;
      }
      default:
        throw fail('not_implemented', `${cmd}: not mocked`);
    }
  }

  const instance: AiMockInstance = {
    isCommand: (cmd) => (AI_COMMANDS as readonly string[]).includes(cmd) || (M9B_COMMANDS as readonly string[]).includes(cmd),
    async handle(cmd, args) {
      if (backend.latencyMs > 0) await new Promise((r) => setTimeout(r, backend.latencyMs));
      const f = backend.failures.findIndex((x) => x.cmd === cmd);
      if (f >= 0) throw backend.failures.splice(f, 1)[0].error;
      try {
        return clone(await dispatch(cmd, args));
      } finally {
        backend.onChange();
      }
    },
    controls: {
      keychain: (provider: AiProviderId) => secrets.get(provider) ?? null,
      state: () => {
        const s = st();
        return clone({ keys: s.keys, chatgpt: { signedIn: s.chatgpt.signedIn, account: s.chatgpt.account, planUsage: s.chatgpt.planUsage }, settings: s.settings, consents: s.consents, available: s.available, mcpExists: s.mcpExists });
      },
      connect: (provider: AiProviderId, opts: { account?: string; planUsage?: boolean } = {}) => {
        const s = st();
        if (provider === 'chatgpt') s.chatgpt = { signedIn: true, account: opts.account ?? 'writer@example.com', planUsage: opts.planUsage ?? true, clientId: 'oaiapp_mock' };
        else if (provider === 'custom') s.settings.endpoint = { id: '0a1b2c3d', ...MOCK_ENDPOINT };
        else if (provider !== 'ollama') setKey(provider, `sk-mock-${provider}`);
        backend.onChange();
      },
      skipDocs: (ids: string[]) => {
        st().skipped = [...ids];
        backend.onChange();
      },
      sceneDelay: (ms: number) => {
        st().sceneMs = ms;
        backend.onChange();
      },
      keepFresh: (on: boolean) => {
        st().settings.keepFresh = on;
        backend.onChange();
      },
      endpoint: (e: Omit<MockEndpoint, 'id'> | null) => {
        st().settings.endpoint = e ? { id: '0a1b2c3d', ...e } : null;
        backend.onChange();
      },
      hostsFailure: (failure: AiFailure | null) => {
        st().hostsFailure = failure;
        backend.onChange();
      },
      model: (m: AiModelRef | null) => {
        st().settings.model = m;
        backend.onChange();
      },
      reply: (r: Reply) => {
        st().replies.push({ ...r });
        backend.onChange();
      },
      replies: (list: Reply[]) => {
        st().replies.push(...list.map((r) => ({ ...r })));
        backend.onChange();
      },
      models: (provider: AiProviderId, list: AiModel[] | { failure: AiFailure }) => {
        st().modelOverrides[provider] = clone(list);
        backend.onChange();
      },
      signin: (provider: AiProviderId, outcome: string) => {
        if (outcome === 'revokeFails') st().revokeFails = true;
        else st().outcomes[provider] = outcome;
        backend.onChange();
      },
      revokeFails: (on = true) => {
        st().revokeFails = on;
        backend.onChange();
      },
      release: () => release.splice(0).forEach((r) => r()),
      holdBuild: (afterScenes: number | null) => {
        st().holdBuild = afterScenes;
        backend.onChange();
      },
      requests: () => clone(st().requests),
      hold: (what: 'task', at = 0) => {
        if (what !== 'task') throw new Error(`hold: unknown ${String(what)}`);
        st().holdTask = at;
        backend.onChange();
      },
      dismissed: () => {
        const v = aiView();
        return v ? dismissedOf(v) : [];
      },
      chatgptAvailable: (on: boolean) => {
        st().available = on;
        backend.onChange();
      },
      mcpExists: (on: boolean) => {
        st().mcpExists = on;
        backend.onChange();
      },
    },
  };
    backend.setResetHook((config) => {
    secrets.clear();
    release.splice(0).forEach((r) => r());
    cancelled.clear();
    building = null;
    taskJob = null;
    taskRelease = null;
    taskCancelled.clear();
    earlyCancel.clear();
    if (config.seed !== 'ai-memory') return;
    const view = openSample();
    if (view) seedMemory(view);
  });
  return instance;
};
