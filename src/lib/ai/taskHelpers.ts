import type { Text } from '@codemirror/state';
import type { BinderNode } from '../ipc';
import { editorSession } from '../stores/editorSession.svelte';
import { ta } from './i18n';
import type { AiCodexIdea, AiPlaceOutcome, AiRange, AiTask, AiTaskEstimate, AiThink } from './ipc';

export type PanelTask = AiTask['kind'] | 'unmark';
export type Scope = 'selection' | 'scene' | 'chapter' | 'part' | 'book';
export type Phase = 'estimate' | 'running' | 'result';

export interface ResultRow {
  outcome: AiPlaceOutcome | 'unreadable';
  text: string;
  replacement?: string;
}

export interface Proposal {
  id: string;
  title: string;
  text: string;
  current: string | null;
  base: string | null;
  state: 'open' | 'used' | 'discarded';
}

export interface TaskContext {
  doc: string | null;
  range: AiRange | null;
  chapter: BinderNode | null;
  part: BinderNode | null;
}

export interface TrackedSelection {
  doc: string;
  from: number;
  to: number;
  text: Text;
  off: () => void;
}

export const PROMPT_MS = 300;

export const SCOPES: Record<PanelTask, Scope[]> = {
  edit: ['selection', 'scene'],
  feedback: ['selection', 'scene'],
  continuity: ['selection', 'scene', 'chapter', 'part'],
  synopsis: ['scene', 'chapter', 'part'],
  unmark: ['scene', 'chapter', 'part'],
  ask: ['book'],
  codex: ['book'],
};

export const THINKS: readonly PanelTask[] = ['ask', 'feedback', 'edit', 'continuity'];
export const THINK_LEVELS: readonly AiThink[] = ['low', 'medium', 'high'];
const THINK_KEY = 'kalem.ai.think';

export function savedThink(): AiThink {
  try {
    const v = localStorage.getItem(THINK_KEY);
    return THINK_LEVELS.includes(v as AiThink) ? (v as AiThink) : 'low';
  } catch {
    return 'low';
  }
}

export function persistThink(t: AiThink): void {
  try {
    localStorage.setItem(THINK_KEY, t);
  } catch {
  }
}

export const VERSION_TITLE = {
  continuity: 'ai.version.continuity',
  feedback: 'ai.version.feedback',
  edit: 'ai.version.edit',
} as const;

export function scenesOf(node: BinderNode): BinderNode[] {
  return node.children.flatMap((c) => (c.kind === 'doc' ? [c] : scenesOf(c)));
}

export const sameText = (a: string | null | undefined, b: string | null | undefined) => (a ?? '').trim() === (b ?? '').trim();

export function composed(): Promise<void> {
  if (!editorSession.composing) return Promise.resolve();
  return new Promise((resolve) => document.addEventListener('compositionend', () => setTimeout(resolve, 0), { once: true, capture: true }));
}

export function sentRangeTarget(sent: AiTask): { doc: string; range: AiRange } | null {
  const range = 'range' in sent ? sent.range : null;
  const one =
    sent.kind === 'feedback' || sent.kind === 'edit'
      ? sent.id
      : sent.kind === 'continuity' && sent.ids.length === 1
        ? sent.ids[0]
        : null;
  return range && one ? { doc: one, range } : null;
}

export function scopeIds(ctx: TaskContext, scope: Scope, task: PanelTask): string[] {
  const folder = scope === 'chapter' ? ctx.chapter : scope === 'part' ? ctx.part : null;
  if (!folder) return ctx.doc ? [ctx.doc] : [];
  if (task !== 'synopsis') return [folder.id];
  const kids = scope === 'chapter' ? scenesOf(folder) : folder.children.filter((n) => n.kind === 'folder');
  return [...kids.map((n) => n.id), folder.id];
}

export function scopeMatchesContext(ctx: TaskContext, s: Scope): boolean {
  if (s === 'book') return true;
  if (!ctx.doc) return false;
  if (s === 'selection') return !!ctx.range;
  if (s === 'chapter') return !!ctx.chapter;
  if (s === 'part') return !!ctx.part;
  return true;
}

export function findCodexIdea(ideas: readonly AiCodexIdea[], name: string): AiCodexIdea | null {
  const key = name.normalize('NFC').toLowerCase();
  return ideas.find((i) => i.name.normalize('NFC').toLowerCase() === key) ?? null;
}

export function estimateReasonText(e: AiTaskEstimate | null): string | null {
  if (!e) return null;
  if (e.reason) return ta(`ai.reason.${e.reason}`);
  return e.fits ? null : ta('ai.reason.too_long');
}

export function buildTaskRequest(
  task: PanelTask,
  ctx: TaskContext,
  scope: Scope,
  prompt: string,
  range: AiRange | null,
): AiTask | null {
  const text = prompt.trim() || null;
  switch (task) {
    case 'edit':
      return ctx.doc ? { kind: 'edit', id: ctx.doc, range, instruction: text } : null;
    case 'feedback':
      return ctx.doc ? { kind: 'feedback', id: ctx.doc, range, focus: text } : null;
    case 'continuity':
      return ctx.doc ? { kind: 'continuity', ids: scopeIds(ctx, scope, task), range } : null;
    case 'synopsis':
      return ctx.doc ? { kind: 'synopsis', ids: scopeIds(ctx, scope, task) } : null;
    case 'ask':
      return { kind: 'ask', question: prompt.trim() };
    case 'codex':
      return { kind: 'codex' };
    case 'unmark':
      return null;
  }
}
