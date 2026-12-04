import { errorText, failureText } from './format';
import { ta } from './i18n';
import { KeepFresh } from './keepFresh';
import { watchProject } from './project.svelte';
import { aiStore } from './store.svelte';
import { aiIpc } from './ipc';
import { registerTasks } from './items';
import { whileModel } from './model.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { ui } from '../stores/ui.svelte';
import { KalemError } from '../ipc';
import type { AiFailure, AiModelRef } from './ipc';

const FRESH_TOAST = 'ai-fresh';

export async function freshBuild(model: AiModelRef): Promise<void> {
  let failure: AiFailure | null = null;
  let error: unknown = null;
  try {
    const built = await aiStore.buildMemory(model, 'stale', true);
    failure = built.stopped ?? built.failed[0]?.failure ?? null;
  } catch (e) {
    if (e instanceof KalemError && e.kind === 'busy') return;
    error = e;
  }
  if (!failure && !error) {
    aiStore.freshResume();
    return;
  }
  aiStore.freshFailed();
  const kind = failure ?? `error:${error instanceof KalemError ? error.kind : 'other'}`;
  if (!aiStore.freshFirst(kind)) return;
  const reason = failure ? failureText(failure) : errorText(error);
  ui.toast(ta('ai.fresh.failed', { reason }), 'info', { key: FRESH_TOAST });
}

let started = false;

export function start(): void {
  if (started) return;
  started = true;
  const fresh = new KeepFresh({
    ready: () => aiStore.freshReady(),
    run: freshBuild,
    setTimeout: (fn, ms) => window.setTimeout(fn, ms),
    clearTimeout: (id) => window.clearTimeout(id),
  });
  editorSession.onSaved(() => void fresh.saved());
  document.addEventListener('keydown', () => fresh.key(), { capture: true, passive: true });
  watchProject();
  void readOverview().then(() => whileModel(registerTasks));
}

async function readOverview(): Promise<void> {
  if (aiStore.overview) return;
  try {
    aiStore.overview = await aiIpc.aiOverview();
  } catch (e) {
    ui.report(e);
  }
}
