import { ariaKeys } from '../platform';
import type { EditorView } from '@codemirror/view';
import { registerCompileCheck, registerNoteTag } from '../editor/extensions';
import { editorView } from '../editor/codemirror';
import { registerFormatItem, type FormatItem } from '../editor/formatItems';
import { registerSpineTile } from '../components/binder/spineTiles';
import { panelRef } from './tile.svelte';
import { isComposing } from '../editor/ime';
import { ipc, type CompileScope, type SearchScope } from '../ipc';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ta, type AiMessageKey } from './i18n';
import { AI_TAG, listenResolves } from './resolve';
import type { PanelTask } from './tasks.svelte';

export const ASK_KEY = { key: 'a', ctrl: true, shift: true, aria: ariaKeys('Control+Shift+A') } as const;

function inScene(): true | { note: string } {
  const id = editorSession.activeId;
  const at = id ? binder.find(id) : null;
  return at && !at.inTrash && at.node.kind === 'doc' ? true : { note: ta('ai.panel.noScene') };
}

async function openTask(task: PanelTask, view: EditorView | null): Promise<void> {
  const [{ aiTasks }, { showPanel }] = await Promise.all([import('./tasks.svelte'), import('./panel')]);
  panelRef.tasks = aiTasks;
  await showPanel();
  await aiTasks.start(task, view);
}

async function openHome(): Promise<void> {
  const [{ aiTasks }, { showPanel }] = await Promise.all([import('./tasks.svelte'), import('./panel')]);
  panelRef.tasks = aiTasks;
  await showPanel();
  aiTasks.openHome();
}

const run = (task: PanelTask) => (view: EditorView) => {
  void openTask(task, view);
  return true;
};

const ITEMS: [string, PanelTask, AiMessageKey, Partial<FormatItem>][] = [
  ['ai-edit', 'edit', 'ai.task.edit', { bubble: true, icon: 'replace', enabled: inScene }],
  ['ai-feedback', 'feedback', 'ai.task.feedback', { bubble: true, icon: 'note', enabled: inScene }],
  ['ai-continuity', 'continuity', 'ai.task.continuity', { enabled: inScene }],
  ['ai-synopsis', 'synopsis', 'ai.item.synopsis', { enabled: inScene }],
  ['ai-codex', 'codex', 'ai.item.codex', {}],
  ['ai-ask', 'ask', 'ai.task.ask', { keys: () => ta('ai.item.askKey'), aria: ASK_KEY.aria }],
  ['ai-unmark', 'unmark', 'ai.task.unmark', { enabled: inScene }],
];

export const taskItems = (): FormatItem[] =>
  ITEMS.map(([id, task, key, rest]) => ({ id, group: 'extension', bubble: false, text: () => ta(key), opens: true, run: run(task), ...rest }));

function isAskKey(e: KeyboardEvent): boolean {
  return (e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && (e.key.toLowerCase() === ASK_KEY.key || e.code === 'KeyA');
}

const NOTE_CSS = '.note[data-tag="ai"]{--c:var(--nezumi)!important}';

export async function unreviewed(scope: CompileScope): Promise<string[]> {
  const where: SearchScope = scope.kind === 'folder' ? { kind: 'folders', ids: [scope.id] } : scope;
  await editorSession.flushAll();
  const res = await ipc.search({ text: String.raw`(?:\+\+|--|~~)\}\{>>@ai:`, regex: true, case: true, whole_word: false, fields: [], scope: where });
  const n = res.total;
  if (!n) return [];
  return [n === 1 ? ta('ai.compile.unreviewedOne') : ta('ai.compile.unreviewed', { n })];
}

export function registerTasks(): () => void {
  const offs = taskItems().map(registerFormatItem);
  offs.push(
    registerSpineTile({
      id: 'ai-tile',
      label: () => ta('ai.spine.open'),
      icon: 'aside',
      tint: 'aside',
      expanded: () => !!panelRef.tasks?.open,
      controls: 'ai-panel-region',
      run: () => {
        if (!project.info) return;
        const t = panelRef.tasks;
        if (t?.open) t.close();
        else void openHome();
      },
    }),
  );
  offs.push(() => {
    const t = panelRef.tasks;
    if (t?.open && !t.running) t.close();
  });
  offs.push(registerNoteTag(AI_TAG, { label: () => ta('ai.note.label') }));
  offs.push(listenResolves());
  offs.push(registerCompileCheck(unreviewed));
  const style = document.createElement('style');
  style.dataset.kalemAi = 'notes';
  style.textContent = NOTE_CSS;
  document.head.append(style);
  offs.push(() => style.remove());
  const key = (e: KeyboardEvent) => {
    if (!isAskKey(e) || e.isComposing || e.keyCode === 229 || !project.info) return;
    if (e.target instanceof Element && e.target.closest('[role="menu"]')) return;
    const view = editorView();
    if (view && isComposing(view)) return;
    e.preventDefault();
    e.stopPropagation();
    void openTask('ask', view);
  };
  window.addEventListener('keydown', key, true);
  offs.push(() => window.removeEventListener('keydown', key, true));
  return () => {
    for (const off of offs) off();
  };
}
