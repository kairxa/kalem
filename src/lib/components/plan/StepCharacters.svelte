<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import { addQueue, mayMoveFocus } from '../../plan/adds';
  import { personFromEntry } from '../../names/family';
  import type { CodexEntry } from '../../ipc';
  import { characterEntries } from '../../plan/steps';
  import { codex, KIND_ICON } from '../../stores/codex.svelte';
  import { names } from '../../stores/names.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { openEntry } from '../codex/open';
  import IconTile from '../ui/IconTile.svelte';
  import AddInput from './AddInput.svelte';
  import PlanField from './PlanField.svelte';

  let list = $state<HTMLElement>();
  const chars = $derived(characterEntries(codex.entries));

  const adds = addQueue();

  async function add(name: string, box: HTMLInputElement) {
    const id = await adds.run(() => codex.create('character', name, [], null));
    if (!id || !mayMoveFocus(adds, box)) return;
    await tick();
    list?.querySelector<HTMLElement>(`[data-testid="plan-character"][data-entry-id="${CSS.escape(id)}"] [data-testid="plan-character-summary"]`)?.focus();
  }

  function family(e: CodexEntry, opener: HTMLElement) {
    ui.familyPanel = { person: personFromEntry(e, null, names.info?.cultures ?? []), entry: e.id, opener };
  }
</script>

{#if !chars.length}
  <p class="empty" data-testid="plan-empty" data-step="3">{t('plan.empty.3')}</p>
{/if}
<ul class="rows" bind:this={list}>
  {#each chars as e (e.id)}
    <li class="row" data-testid="plan-character" data-entry-id={e.id}>
      <div class="who">
        <IconTile icon={KIND_ICON.character} tint={e.tint ?? KIND_ICON.character} />
        <span class="name" data-testid="plan-character-name">{e.title}</span>
        <span class="tools">
          <button class="tool" data-testid="plan-character-family" aria-label={t('family.openFor', { name: e.title })} onclick={(ev) => family(e, ev.currentTarget)}>{t('family.button')}</button>
          <button class="tool" data-testid="plan-character-open" aria-label={t('plan.openSheetOf', { name: e.title })} onclick={() => void openEntry(e.id)}>{t('plan.openSheet')}</button>
        </span>
      </div>
      <PlanField
        multiline
        class="summary"
        testid="plan-character-summary"
        label={t('plan.summaryOf', { name: e.title })}
        placeholder={t('plan.summaryPlaceholder')}
        value={e.summary}
        oncommit={(text) => codex.set(e.id, { summary: text || null })}
      />
    </li>
  {/each}
</ul>
<AddInput testid="plan-character-add" placeholder={t('plan.addCharacter')} onadd={(name, box) => void add(name, box)} />

<style>
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 2px;
  }
  .name {
    font-family: var(--serif);
    font-size: 19px;
    color: var(--ink);
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .tools {
    margin-left: auto;
    display: flex;
    gap: 4px;
  }
  .tool {
    padding: 2px 8px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-3);
    transition:
      color 0.2s,
      background-color 0.2s;
  }
  .tool:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .tool:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .row :global(.pf.summary) {
    font-family: var(--serif);
    font-size: 16px;
    line-height: 1.55;
    color: var(--ink-2);
    margin-left: 26px;
    width: calc(100% - 26px);
  }
  .empty {
    margin: 0 0 12px;
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-3);
  }
  @media (prefers-reduced-motion: reduce) {
    .tool {
      transition: none;
    }
  }
</style>
