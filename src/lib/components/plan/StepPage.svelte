<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import { addQueue, mayMoveFocus } from '../../plan/adds';
  import { planFolders } from '../../plan/steps';
  import { binder } from '../../stores/binder.svelte';
  import { project } from '../../stores/project.svelte';
  import AddInput from './AddInput.svelte';
  import PlanField from './PlanField.svelte';

  let list = $state<HTMLElement>();
  const folders = $derived(planFolders(binder.tree));
  const paragraph = $derived(project.info?.synopsis?.trim() ?? '');

  const adds = addQueue();

  async function add(title: string, box: HTMLInputElement) {
    const id = await adds.run(async () => {
      const root = binder.tree?.manuscript.id;
      return root ? binder.createWithMeta(root, 'folder', title, null) : null;
    });
    if (!id || !mayMoveFocus(adds, box)) return;
    await tick();
    list?.querySelector<HTMLElement>(`[data-testid="plan-folder"][data-id="${CSS.escape(id)}"] [data-testid="plan-folder-synopsis"]`)?.focus();
  }
</script>

<figure class="ref">
  <figcaption class="cap">{t('plan.refParagraph')}</figcaption>
  {#if paragraph}
    <blockquote data-testid="plan-ref">{paragraph}</blockquote>
  {:else}
    <blockquote class="none" data-testid="plan-ref">{t('plan.refNone')}</blockquote>
  {/if}
</figure>

{#if !folders.length}
  <p class="empty" data-testid="plan-empty" data-step="4">{t('plan.empty.4')}</p>
{/if}
<ul class="rows" bind:this={list}>
  {#each folders as f (f.node.id)}
    <li class="row" class:part={f.node.children.length > 0 && f.node.children.every((c) => c.kind === 'folder')} data-testid="plan-folder" data-id={f.node.id} data-depth={f.depth} style:--depth={f.depth}>
      <span class="title" data-testid="plan-folder-title">{f.node.title}</span>
      <PlanField
        multiline
        class="fsyn"
        testid="plan-folder-synopsis"
        label={t('plan.synopsisOf', { title: f.node.title })}
        placeholder={t('plan.folderPlaceholder')}
        value={f.node.synopsis}
        oncommit={(text) => binder.setMeta(f.node.id, { synopsis: text || null })}
      />
    </li>
  {/each}
</ul>
<AddInput testid="plan-folder-add" placeholder={t('plan.addChapter')} onadd={(title, box) => void add(title, box)} />

<style>
  .ref {
    margin: 0 0 26px;
    padding: 0 0 0 16px;
    border-left: 2px solid var(--line);
  }
  .cap {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
    margin-bottom: 4px;
  }
  blockquote {
    margin: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
    line-height: 1.6;
    color: var(--ink-2);
  }
  blockquote.none {
    color: var(--ink-3);
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .row {
    padding-left: calc(var(--depth) * 22px);
  }
  .title {
    display: block;
    font-family: var(--serif);
    font-size: 18px;
    color: var(--ink);
    padding: 0 0 2px;
    overflow-wrap: anywhere;
  }
  .part .title {
    font-family: inherit;
    font-size: 12px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .row :global(.pf.fsyn) {
    font-family: var(--serif);
    font-size: 16px;
    line-height: 1.6;
    color: var(--ink-2);
    margin: 0 -8px;
    width: calc(100% + 16px);
  }
  .empty {
    margin: 0 0 12px;
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-3);
  }
</style>
