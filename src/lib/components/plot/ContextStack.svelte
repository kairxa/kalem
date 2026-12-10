<script lang="ts">
  import { onMount } from 'svelte';
  import { unfold } from '../../actions/motion';
  import { editorView } from '../../editor/codemirror';
  import { t } from '../../i18n';
  import { contextLevels, type ContextLevel } from '../../plot/context';
  import { binder } from '../../stores/binder.svelte';
  import { project } from '../../stores/project.svelte';
  import { settings } from '../../stores/settings.svelte';
  import Icon from '../ui/Icon.svelte';

  let { id }: { id: string } = $props();

  const uid = $props.id();
  let toggleEl = $state<HTMLButtonElement>();
  type SynopsisEditor = typeof import('./ContextSynopsis.svelte')['default'];
  let Synopsis = $state<SynopsisEditor | null>(null);
  onMount(() => {
    void import('./ContextSynopsis.svelte').then((m) => (Synopsis = m.default));
  });
  const items = $derived(contextLevels(binder.tree, project.info, id));
  const open = $derived(settings.contextOpen);
  const LABEL: Record<ContextLevel, 'context.book' | 'context.part' | 'context.chapter'> = {
    book: 'context.book',
    part: 'context.part',
    chapter: 'context.chapter',
  };
  const crumbs = $derived(items.map((i) => (i.level === 'book' ? t('context.book') : i.title)).join(' › '));

  function refocus() {
    if (toggleEl?.isConnected) toggleEl.focus();
    else editorView()?.focus();
  }
</script>

{#if items.length}
  <section class="ctx" data-testid="context-stack" aria-label={t('context.label')}>
    <button
      bind:this={toggleEl}
      class="tog"
      class:open
      data-testid="context-stack-toggle"
      aria-expanded={open}
      aria-controls="{uid}-list"
      title={open ? t('context.hide') : t('context.show')}
      onclick={() => settings.set('contextOpen', !open)}
    >
      <Icon name="chev" size={9} class="chev" />
      <span class="crumbs">{crumbs}</span>
    </button>
    {#if open}
      <div class="list" id="{uid}-list" data-testid="context-stack-list" transition:unfold={{ duration: 180 }}>
        <dl class="list-in">
          {#each items as item (item.id)}
            <div class="item" data-testid="context-item" data-level={item.level} data-id={item.id}>
              <dt class="lab" data-testid="context-item-label">{t(LABEL[item.level])}</dt>
              {#if item.level === 'book'}
                <dd class="txt" data-testid="context-item-text">{item.text}</dd>
              {:else}
                <dd class="txt">
                  {#if Synopsis}
                    <Synopsis {item} label={t(LABEL[item.level])} ongone={refocus} />
                  {:else}
                    {item.text}
                  {/if}
                </dd>
              {/if}
            </div>
          {/each}
        </dl>
      </div>
    {/if}
  </section>
{/if}

<style>
  .ctx {
    display: flex;
    flex-direction: column;
    margin-bottom: 12px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--line-soft);
  }
  .tog {
    align-self: flex-start;
    display: inline-flex;
    align-items: baseline;
    gap: 7px;
    max-width: 100%;
    margin: 0 -6px;
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    line-height: 1.45;
    color: var(--ink-3);
    text-align: left;
    transition: color 0.2s;
  }
  .tog:hover,
  .tog.open {
    color: var(--ink-2);
  }
  .tog:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .tog :global(.chev) {
    flex: none;
    transition: transform 0.2s var(--ease);
  }
  .tog.open :global(.chev) {
    transform: rotate(90deg);
  }
  .crumbs {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .list-in {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding-top: 10px;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .lab {
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .txt {
    margin: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 14px;
    line-height: 1.5;
    color: var(--ink-2);
    font-variation-settings: 'opsz' 14;
    overflow-wrap: anywhere;
  }
  @media (prefers-reduced-motion: reduce) {
    .tog,
    .tog :global(.chev) {
      transition: none;
    }
  }
</style>
