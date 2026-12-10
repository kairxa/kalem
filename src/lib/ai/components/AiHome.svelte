<script lang="ts">
  import { onMount } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { onViewUpdate } from '../../editor/viewUpdates';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { formatInt } from '../format';
  import { ta, type AiMessageKey } from '../i18n';
  import { aiStore } from '../store.svelte';
  import { aiTasks, THINK_LEVELS, type PanelTask } from '../tasks.svelte';

  const uid = $props.id();

  const inScene = $derived.by(() => {
    const id = editorSession.activeId;
    const at = id ? binder.find(id) : null;
    return !!at && !at.inTrash && at.node.kind === 'doc';
  });

  let selected = $state(!(editorView()?.state.selection.main.empty ?? true));
  onMount(() =>
    onViewUpdate((u) => {
      if (u.view === editorView() && u.selectionSet) selected = !u.state.selection.main.empty;
    }),
  );

  const SCENE: [PanelTask, AiMessageKey][] = [
    ['feedback', 'ai.home.feedback'],
    ['edit', 'ai.home.edit'],
    ['continuity', 'ai.home.continuity'],
    ['synopsis', 'ai.home.synopsis'],
  ];

  const memory = $derived(aiStore.memory);

  function pick(task: PanelTask): void {
    if (!inScene && task !== 'codex' && task !== 'ask') return;
    void aiTasks.pick(task, editorView());
  }

</script>

<div class="home" data-testid="ai-home">
  <fieldset class="think" data-testid="ai-home-think" aria-describedby="{uid}-think-for">
    <legend>{ta('ai.think.label')}</legend>
    <div class="levels">
      {#each THINK_LEVELS as level (level)}
        <label class="choice">
          <input type="radio" name="{uid}-think" value={level} data-think={level} checked={aiTasks.think === level} onchange={() => aiTasks.setThink(level)} />
          {ta(`ai.think.${level}` as AiMessageKey)}
        </label>
      {/each}
    </div>
    <p class="dim hint" id="{uid}-think-for">{ta('ai.home.thinkFor')}</p>
  </fieldset>

  <section aria-labelledby="{uid}-scene">
    <h3 class="label-caps" id="{uid}-scene">{ta('ai.home.scene')}</h3>
    <p class="dim uses" data-testid="ai-home-uses" data-uses={!inScene ? 'none' : selected ? 'selection' : 'scene'}>
      {!inScene ? ta('ai.panel.noScene') : selected ? ta('ai.home.usesSelection') : ta('ai.home.usesScene')}
    </p>
    <ul class="rows">
      {#each SCENE as [task, desc] (task)}
        <li>
          <button
            type="button"
            class="row"
            data-testid="ai-home-{task}"
            aria-disabled={!inScene}
            aria-describedby="{uid}-d-{task}"
            onclick={() => pick(task)}
          >
            <span class="name">{ta(`ai.task.${task}` as AiMessageKey)}</span>
            <span class="desc" id="{uid}-d-{task}">{ta(desc)}</span>
          </button>
        </li>
      {/each}
      <li>
        <button type="button" class="row light" data-testid="ai-home-unmark" aria-disabled={!inScene} aria-describedby="{uid}-d-unmark" onclick={() => pick('unmark')}>
          <span class="name">{ta('ai.task.unmark')}</span>
          <span class="desc" id="{uid}-d-unmark">{ta('ai.home.unmark')}</span>
        </button>
      </li>
    </ul>
  </section>

  <section aria-labelledby="{uid}-book">
    <h3 class="label-caps" id="{uid}-book">{ta('ai.home.book')}</h3>
    <ul class="rows">
      <li>
        <button type="button" class="row" data-testid="ai-home-ask" aria-describedby="{uid}-d-ask" aria-keyshortcuts="Control+Shift+A" onclick={() => pick('ask')}>
          <span class="name">{ta('ai.task.ask')} <span class="keys">{ta('ai.item.askKey')}</span></span>
          <span class="desc" id="{uid}-d-ask">{ta('ai.home.ask')}</span>
        </button>
      </li>
      <li>
        <button type="button" class="row" data-testid="ai-home-codex" aria-describedby="{uid}-d-codex" onclick={() => pick('codex')}>
          <span class="name">{ta('ai.task.codex')}</span>
          <span class="desc" id="{uid}-d-codex">{ta('ai.home.codex')}</span>
        </button>
      </li>
    </ul>
    <div class="memory">
      <p class="dim" data-testid="ai-home-memory" aria-live="polite" data-built={memory?.built ?? 0} data-scenes={memory?.scenes ?? 0}>
        {#if aiStore.build}
          {ta('ai.memory.refreshing')}
        {:else if memory}
          {ta('ai.home.memory', { built: formatInt(memory.built), scenes: formatInt(memory.scenes) })}{#if memory.changed}{` · ${ta('ai.memory.touched', { n: formatInt(memory.changed) })}`}{/if}{#if memory.stale}{` · ${ta('ai.memory.changed', { n: formatInt(memory.stale) })}`}{/if}
        {/if}
      </p>
      <button type="button" class="link" data-testid="ai-home-memory-open" onclick={() => aiTasks.openMemorySheet()}>{ta('ai.home.memoryOpen')}</button>
    </div>
  </section>
</div>

<style>
  .home {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .keys {
    margin-left: 6px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .think {
    border: 0;
    margin: 0 0 6px;
    padding: 0 0 14px;
    min-width: 0;
    border-bottom: 1px solid var(--line-soft);
  }
  legend {
    display: block;
    padding: 0;
    margin: 0 0 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .levels {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 16px;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 3px 0;
    color: var(--ink);
    cursor: pointer;
    font-size: 13px;
  }
  .choice input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--akari);
    cursor: inherit;
  }
  .hint {
    margin: 4px 0 0;
    font-size: 12px;
    line-height: 1.45;
  }
  .uses {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
  }
  .dim {
    color: var(--ink-3);
  }
  section + section {
    margin-top: 14px;
  }
  h3 {
    margin: 0 0 4px;
  }
  .rows {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
  }
  .row {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    width: 100%;
    padding: 7px 8px;
    margin: 0 -8px;
    border-radius: var(--radius-btn);
    text-align: left;
    color: var(--ink);
  }
  .row:hover:not([aria-disabled='true']) {
    background: var(--bg-hover);
  }
  .row[aria-disabled='true'] {
    cursor: default;
  }
  .row[aria-disabled='true'] .name {
    color: var(--ink-3);
  }
  .name {
    font-size: 13px;
  }
  .light .name {
    color: var(--ink-2);
  }
  .desc {
    font-size: 12px;
    line-height: 1.4;
    color: var(--ink-3);
  }
  .memory {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    margin-top: 8px;
  }
  .memory p {
    margin: 0;
    font-size: 12px;
  }
  .link {
    white-space: nowrap;
    padding: 3px 0;
    font-size: 12px;
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
</style>
