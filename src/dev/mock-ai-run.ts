import type { AiFailure } from '../lib/ipc/types/AiFailure';
import type { AiMemoryFailed } from '../lib/ipc/types/AiMemoryFailed';
import type { AiSend } from '../lib/ipc/types/AiSend';
import type { SceneMemory } from '../lib/ipc/types/SceneMemory';
import { assemble } from './mock-ai-context';
import {
  AI_TAG,
  EDIT_MAX_WORDS,
  ITEM_CAP,
  OUTPUT,
  codexCandidates,
  codexIdeas,
  codexInput,
  codexOk,
  continuityInput,
  continuityOk,
  continuityText,
  earlierLine,
  editOk,
  entriesBlock,
  feedbackOk,
  field,
  filterEdits,
  noteText,
  parseItems,
  plainText,
  resolveCites,
  resolveEntries,
  sceneInput,
  stripComments,
  synopsisText,
  textOf,
  titledInput,
  trim,
  trimEnd,
  wordsOf,
  type AiCite,
  type AiCodexCandidate,
  type AiCodexIdea,
  type AiPlaceItem,
  type AiRange,
  type AiTask,
  type AiTaskKind,
  type TaskEntry,
} from './mock-ai-tasks';
import { tokens } from './mock-ai-tokens';

export interface TaskBook {
  title: string;
  logline: string | null;
  synopsis: string | null;
  scenes: { id: string; title: string; body: string; synopsis: string | null }[];
  entries: TaskEntry[];
  folders: { id: string; title: string; synopsis: string | null; children: ({ scene: string } | { folder: string })[] }[];
  fresh: Map<string, SceneMemory>;
  all: Map<string, SceneMemory>;
  dismissed: string[];
}

export interface Planned {
  target: string;
  instructions: string;
  shared: string | null;
  input: string;
  maxOutput: number;
  tokens: number;
  baseHash: string | null;
  at: number | null;
}

export interface Plan {
  kind: AiTaskKind;
  requests: Planned[];
  sends: AiSend[];
  words: number;
  entries: number;
  lore: number;
  memoryNeeded: boolean;
  memoryFresh: boolean;
  editTooLong: boolean;
  keys: string[];
  candidates: AiCodexCandidate[];
}

const fail = (kind: string, message: string) => ({ kind, message });
const SEND_ORDER: AiSend[] = ['scene_titles', 'scene_text', 'synopses', 'codex_entries', 'lore_entries'];
const sortSends = (v: AiSend[]): AiSend[] => SEND_ORDER.filter((k) => v.includes(k));

const sceneOf = (b: TaskBook, id: string) => b.scenes.find((s) => s.id === id);
const folderOf = (b: TaskBook, id: string) => b.folders.find((f) => f.id === id);

function positions(b: TaskBook): Map<string, number> {
  const out = new Map<string, number>();
  const walk = (id: string, depth: number) => {
    if (depth > 64 || out.has(id)) return;
    out.set(id, out.size);
    for (const c of folderOf(b, id)?.children ?? []) {
      if ('scene' in c) {
        if (!out.has(c.scene)) out.set(c.scene, out.size);
      } else walk(c.folder, depth + 1);
    }
  };
  if (b.folders[0]) walk(b.folders[0].id, 0);
  for (const s of b.scenes) if (!out.has(s.id)) out.set(s.id, out.size);
  return out;
}

const sortedTargets = (b: TaskBook, ids: string[]): string[] => {
  const pos = positions(b);
  const at = (id: string) => pos.get(id) ?? Number.MAX_SAFE_INTEGER;
  const v = [...ids].sort((x, y) => at(x) - at(y));
  return v.filter((id, i) => i === 0 || v[i - 1] !== id);
};

function scenesUnder(b: TaskBook, id: string, depth = 0): string[] {
  const f = folderOf(b, id);
  if (!f || depth > 64) return [];
  return f.children.flatMap((c) => ('scene' in c ? (sceneOf(b, c.scene) ? [c.scene] : []) : scenesUnder(b, c.folder, depth + 1)));
}

function folderLines(b: TaskBook, id: string, out: { text: string; words: number }, depth: number): void {
  const f = folderOf(b, id);
  if (!f || depth > 64) return;
  for (const c of f.children) {
    if ('scene' in c) {
      const s = sceneOf(b, c.scene);
      if (!s) continue;
      const sy = s.synopsis !== null ? trim(s.synopsis) : '';
      const m = b.fresh.get(s.id);
      let text: string;
      if (sy) text = sy;
      else if (m) text = m.summary;
      else {
        const t = stripComments(s.body);
        out.words += wordsOf(t);
        text = trimEnd(t);
      }
      out.text += `## ${s.title}\n${text}\n\n`;
      continue;
    }
    const sub = folderOf(b, c.folder);
    if (!sub) continue;
    const sy = sub.synopsis !== null ? trim(sub.synopsis) : '';
    if (sy) out.text += `## ${sub.title}\n${sy}\n\n`;
    else folderLines(b, c.folder, out, depth + 1);
  }
}

export function planTask(b: TaskBook, task: AiTask, o: { prompt: (k: AiTaskKind) => string; hash: (body: string) => string; context: number }): Plan {
  const kind = task?.kind as AiTaskKind;
  if (!OUTPUT[kind]) throw fail('invalid', `unknown task ${String(kind)}`);
  const instructions = o.prompt(kind);
  const hasLore = b.entries.some((e) => e.kind === 'lore');
  const lore = b.entries.filter((e) => e.kind === 'lore').length;
  const p: Plan = { kind, requests: [], sends: [], words: 0, entries: 0, lore: 0, memoryNeeded: false, memoryFresh: false, editTooLong: false, keys: [], candidates: [] };
  const req = (target: string, shared: string | null, input: string, baseHash: string | null = null, at: number | null = null): Planned => ({
    target,
    instructions,
    shared,
    input,
    maxOutput: OUTPUT[kind].cap,
    tokens: tokens(instructions) + (shared === null ? 0 : tokens(shared)) + tokens(input),
    baseHash,
    at,
  });
  const need = (id: string) => {
    const s = sceneOf(b, id);
    if (!s) throw fail('not_found', `not found: ${id}`);
    return s;
  };
  const oneScene = (id: string, range: AiRange | null) => {
    const s = need(id);
    if (range && range.start > range.end) throw fail('invalid', 'a range ends before it starts');
    return { s, text: textOf(s.body, range), base: o.hash(s.body), at: range ? Math.min(range.end, s.body.length) : s.body.length };
  };
  const withLore = (v: AiSend[]): AiSend[] => (hasLore ? [...v, 'lore_entries'] : v);
  switch (task.kind) {
    case 'synopsis': {
      let folders = false;
      for (const id of sortedTargets(b, task.ids ?? [])) {
        const s = sceneOf(b, id);
        if (s) {
          const text = stripComments(s.body);
          p.words += wordsOf(text);
          p.requests.push(req(id, null, sceneInput(s, text), o.hash(s.body)));
        } else if (folderOf(b, id)) {
          folders = true;
          const lines = { text: '', words: 0 };
          folderLines(b, id, lines, 0);
          p.words += lines.words;
          p.requests.push(req(id, null, `Folder: ${folderOf(b, id)!.title}\n\n${lines.text}`));
        } else throw fail('not_found', `not found: ${id}`);
      }
      p.sends = ['scene_titles', 'scene_text', ...(folders ? (['synopses'] as AiSend[]) : [])];
      break;
    }
    case 'continuity': {
      const targets: string[] = [];
      for (const id of sortedTargets(b, task.ids ?? [])) {
        if (sceneOf(b, id)) targets.push(id);
        else if (folderOf(b, id)) targets.push(...scenesUnder(b, id));
        else throw fail('not_found', `not found: ${id}`);
      }
      const list = [...new Set(targets)];
      if (task.range && (list.length !== 1 || (task.ids ?? []).length !== 1)) throw fail('invalid', 'a range goes with one scene');
      const shared = b.entries.length ? entriesBlock(b.entries) : null;
      let usedMemory = false;
      for (const id of list) {
        const { s, text, base, at } = oneScene(id, task.range);
        p.words += wordsOf(text);
        const earlier: string[] = [];
        for (const e of b.scenes.slice(0, b.scenes.findIndex((y) => y.id === id))) {
          const m = b.fresh.get(e.id);
          const line = m ? earlierLine(e.title, m, b.entries) : null;
          if (line) earlier.push(line);
        }
        if (earlier.length) usedMemory = true;
        p.requests.push(req(id, shared, continuityInput({ id: s.id, title: s.title, body: s.body, synopsis: null }, text, earlier), base, at));
      }
      p.entries = b.entries.length;
      p.lore = lore;
      p.sends = withLore(['scene_titles', 'scene_text', 'codex_entries']);
      if (usedMemory) p.sends.push('synopses');
      break;
    }
    case 'feedback':
    case 'edit': {
      const { s, text, base, at } = oneScene(task.id, task.range);
      p.words = wordsOf(text);
      if (task.kind === 'edit') p.editTooLong = p.words > EDIT_MAX_WORDS;
      const extra: [string, string | null] = task.kind === 'feedback' ? ['Focus', task.focus] : ['Instruction', task.instruction];
      p.requests.push(req(s.id, null, titledInput(s.title, text, extra), base, at));
      p.sends = ['scene_titles', 'scene_text'];
      break;
    }
    case 'ask': {
      const q = trim(task.question ?? '');
      if (!q) throw fail('invalid', 'the question is blank');
      const input = `Question: ${q}`;
      const budget = Math.max(0, o.context - (tokens(instructions) + tokens(input) + OUTPUT.ask.cap + 512));
      const cx = assemble(b, b.fresh, budget, q);
      for (const id of cx.scenes) {
        const s = sceneOf(b, id);
        if (s) p.words += wordsOf(stripComments(s.body));
      }
      p.keys = cx.keys;
      p.requests.push(req('', cx.text, input));
      p.entries = b.entries.length;
      p.lore = lore;
      p.sends = [...withLore(['scene_titles', 'scene_text', 'codex_entries']), 'synopses'];
      break;
    }
    case 'codex': {
      p.memoryNeeded = b.all.size === 0;
      p.candidates = codexCandidates(
        b.scenes.map((s) => ({ id: s.id, body: s.body, memory: b.all.get(s.id) ?? null })),
        b.entries,
        b.dismissed,
      );
      if (p.candidates.length) p.requests.push(req('', sharedBlock(b.entries), codexInput(p.candidates)));
      p.entries = b.entries.length;
      p.lore = lore;
      p.sends = [...withLore(['codex_entries']), 'synopses', 'scene_text'];
      break;
    }
  }
  p.sends = sortSends(p.sends);
  p.memoryFresh = p.requests.length > 0 && p.requests.every((r) => r.target !== '' && b.fresh.has(r.target));
  return p;
}

function sharedBlock(entries: TaskEntry[]): string | null {
  if (!entries.length) return null;
  return [...entries]
    .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
    .map((e) => `${e.id}\t${e.kind}\t${e.title}\t${e.aliases.filter((a) => !a.disabled).map((a) => a.text).join('; ')}\n`)
    .join('');
}

const fitsIn = (p: Plan, context: number): boolean => p.requests.every((r) => r.tokens + r.maxOutput <= context);

export function estimateOf(p: Plan, f: { context: number; price: [number, number] | null; cloud: boolean; missing: AiSend[] }) {
  const input = p.requests.reduce((n, r) => n + r.tokens, 0);
  const output = OUTPUT[p.kind].expected * p.requests.length;
  const fit = fitsIn(p, f.context);
  return {
    kind: p.kind,
    requests: p.requests.length,
    input_tokens: input,
    output_tokens: output,
    context: f.context,
    fits: fit && !p.editTooLong,
    cost_usd: f.price ? Math.round(((input * f.price[0] + output * f.price[1]) / 1e6) * 1e6) / 1e6 : null,
    cloud: f.cloud,
    consent_needed: f.missing.length > 0,
    missing_sends: sortSends(f.missing),
    sends: p.sends,
    words: p.words,
    entries: p.entries,
    lore: p.lore,
    memory_needed: p.memoryNeeded,
    memory_fresh: p.memoryFresh,
    reason: p.editTooLong ? ('edit_too_long' as const) : !fit ? ('too_long' as const) : p.memoryNeeded ? ('no_memory' as const) : null,
  };
}

export type Got =
  | { kind: 'synopsis'; item: { id: string; text: string; current: string | null; base_hash: string | null } }
  | { kind: 'notes' | 'edits'; doc: string; base_hash: string; items: AiPlaceItem[] }
  | { kind: 'answer'; text: string; cites: AiCite[] }
  | { kind: 'codex'; ideas: AiCodexIdea[] };

export function parseReply(b: TaskBook, p: Plan, r: Planned, text: string): [Got, number] | null {
  const body = sceneOf(b, r.target)?.body ?? '';
  const fresh = (items: AiPlaceItem[]) => items.filter((i) => !(i.kind === 'note' && i.anchor && body.includes(`{==${trim(i.anchor)}==}{>>${AI_TAG} ${noteText(i.text)}<<}`)));
  switch (p.kind) {
    case 'synopsis': {
      const t = synopsisText(text);
      if (t === null) return null;
      const current = sceneOf(b, r.target) ? sceneOf(b, r.target)!.synopsis : (folderOf(b, r.target)?.synopsis ?? null);
      return [{ kind: 'synopsis', item: { id: r.target, text: t, current, base_hash: r.baseHash } }, 0];
    }
    case 'continuity': {
      const got = parseItems(text, ITEM_CAP.continuity, continuityOk);
      if (!got) return null;
      const items: AiPlaceItem[] = got.items.map((o) => ({
        kind: 'note',
        anchor: field(o, 'quote'),
        text: continuityText(field(o, 'problem') ?? '', resolveEntries(Array.isArray(o.entries) ? (o.entries as unknown[]).filter((x): x is string => typeof x === 'string') : [], b.entries)),
        at: null,
      }));
      return [{ kind: 'notes', doc: r.target, base_hash: r.baseHash ?? '', items: fresh(items) }, got.unreadable];
    }
    case 'feedback': {
      const got = parseItems(text, ITEM_CAP.feedback, feedbackOk);
      if (!got) return null;
      const items: AiPlaceItem[] = got.items.map((o) => {
        const q = field(o, 'quote') || null;
        return { kind: 'note', anchor: q, text: field(o, 'note') ?? '', at: q ? null : r.at };
      });
      return [{ kind: 'notes', doc: r.target, base_hash: r.baseHash ?? '', items: fresh(items) }, got.unreadable];
    }
    case 'edit': {
      const got = parseItems(text, Number.MAX_SAFE_INTEGER, editOk);
      if (!got) return null;
      const f = filterEdits(got.items.map((o) => ({ old: o.old as string, new: o.new as string, why: field(o, 'why') ?? '' })), body);
      return [{ kind: 'edits', doc: r.target, base_hash: r.baseHash ?? '', items: f.kept.slice(0, ITEM_CAP.edit).map((e) => ({ kind: 'edit', old: e.old, new: e.new, why: e.why })) }, got.unreadable + f.dropped];
    }
    case 'ask': {
      const t = plainText(text);
      if (t === null) return null;
      return [{ kind: 'answer', ...resolveCites(t, p.keys, (doc) => sceneOf(b, doc)?.body ?? null) }, 0];
    }
    case 'codex': {
      const got = parseItems(text, Number.MAX_SAFE_INTEGER, codexOk);
      if (!got) return null;
      const c = codexIdeas(got.items, p.candidates, b.entries);
      return [{ kind: 'codex', ideas: c.ideas }, got.unreadable + c.unreadable];
    }
  }
}

function resultOf(kind: AiTaskKind, got: Got[]): unknown {
  if (!got.length) return null;
  const g = got[0];
  switch (kind) {
    case 'synopsis':
      return { kind: 'synopsis', items: got.flatMap((x) => (x.kind === 'synopsis' ? [x.item] : [])) };
    case 'continuity':
    case 'feedback':
      return { kind: 'notes', docs: got.flatMap((x) => (x.kind === 'notes' ? [{ doc: x.doc, base_hash: x.base_hash, items: x.items }] : [])) };
    case 'edit':
      return g.kind === 'edits' ? { kind: 'edits', doc: g.doc, base_hash: g.base_hash, items: g.items } : null;
    case 'ask':
      return g.kind === 'answer' ? { kind: 'answer', text: g.text, cites: g.cites } : null;
    case 'codex':
      return g.kind === 'codex' ? { kind: 'codex', ideas: g.ideas } : null;
  }
}

const isEmpty = (r: unknown): boolean => {
  const x = r as { kind: string; docs?: { items: unknown[] }[]; items?: unknown[]; ideas?: unknown[] } | null;
  if (!x) return true;
  if (x.kind === 'notes') return x.docs!.every((d) => !d.items.length);
  if (x.kind === 'answer') return false;
  return !(x.items ?? x.ideas ?? []).length;
};

export interface Answer {
  state: 'done' | 'empty' | 'partial' | 'failed' | 'stopped' | 'cancelled';
  result: unknown;
  failed: AiMemoryFailed[];
  failure: AiFailure | null;
  detail: string | null;
  unreadable: number;
  input_tokens: number;
  output_tokens: number;
  cached_tokens: number;
}

const STOPS: AiFailure[] = ['no_credentials', 'auth_failed', 'signin_expired', 'plan_usage_disabled', 'not_eligible', 'usage_limit', 'consent_required', 'not_available_yet', 'out_of_room', 'no_route', 'endpoint_not_found'];

const answerOf = (state: Answer['state']): Answer => ({ state, result: null, failed: [], failure: null, detail: null, unreadable: 0, input_tokens: 0, output_tokens: 0, cached_tokens: 0 });
const failedAnswer = (failure: AiFailure, detail: string | null = null): Answer => ({ ...answerOf(STOPS.includes(failure) ? 'stopped' : 'failed'), failure, detail });

export interface RunEnv {
  missing(sends: AiSend[]): AiSend[];
  credentials(): AiFailure | null;
  context: number;
  send(r: Planned, i: number): Promise<{ text?: string; failure?: AiFailure; detail?: string | null }>;
  cancelled(): boolean;
  progress(done: number, total: number, id: string | null): void;
}

export async function runPlan(b: TaskBook, p: Plan, env: RunEnv): Promise<Answer> {
  if (env.cancelled()) return answerOf('cancelled');
  if (env.missing(p.sends).length) return failedAnswer('consent_required');
  const cf = env.credentials();
  if (cf) return failedAnswer(cf);
  if (p.editTooLong) return failedAnswer('context_too_long', 'edit_too_long');
  if (!fitsIn(p, env.context)) return failedAnswer('context_too_long');
  if (!p.requests.length) return answerOf('empty');
  const total = p.requests.length;
  const batch = total > 1;
  const out = answerOf('done');
  const got: Got[] = [];
  let done = 0;
  for (let i = 0; i < total; i++) {
    const r = p.requests[i];
    if (env.cancelled()) {
      out.state = 'cancelled';
      break;
    }
    if (batch) env.progress(done, total, r.target);
    const reply = await env.send(r, i);
    if (reply.failure) {
      if (reply.failure === 'cancelled') {
        out.state = 'cancelled';
        break;
      }
      if (!batch) return { ...failedAnswer(reply.failure, reply.detail ?? null), input_tokens: out.input_tokens, output_tokens: out.output_tokens };
      if (STOPS.includes(reply.failure)) {
        out.state = 'stopped';
        out.failure = reply.failure;
        out.detail = reply.detail ?? null;
        break;
      }
      out.failed.push({ id: r.target, failure: reply.failure });
      done++;
      continue;
    }
    const text = reply.text ?? '';
    out.input_tokens += r.tokens;
    out.output_tokens += tokens(text);
    const parsed = parseReply(b, p, r, text);
    if (parsed) {
      out.unreadable += parsed[1];
      got.push(parsed[0]);
    } else if (batch) out.failed.push({ id: r.target, failure: 'bad_response' });
    else return { ...failedAnswer('bad_response'), input_tokens: out.input_tokens, output_tokens: out.output_tokens };
    done++;
  }
  if (batch) env.progress(done, total, null);
  if (out.state === 'done' && out.failed.length) {
    if (!got.length) {
      out.state = 'failed';
      out.failure = out.failed[0].failure;
    } else out.state = 'partial';
  }
  out.result = resultOf(p.kind, got);
  if (out.state === 'done' && isEmpty(out.result)) out.state = 'empty';
  return out;
}
