<script lang="ts">
  import { t } from '../../i18n';
  import { formatIsoDate } from '../../i18n/dates';
  import type { BinderNode } from '../../ipc';
  import { codex } from '../../stores/codex.svelte';
  import { displayValue, fieldName } from '../../stores/fields';
  import { deskRoom, hasWideMargin } from '../../stores/media.svelte';
  import { project } from '../../stores/project.svelte';

  let { node, onedit }: { node: BinderNode; onedit?: (key: string) => void } = $props();

  const items = $derived.by(() => {
    const pov = project.info?.fields.find((f) => f.key === 'pov');
    const when = displayValue(node.meta.story_date);
    const list: { key: string; label: string; value: string }[] = [
      { key: 'pov', label: pov ? fieldName(pov) : t('field.pov'), value: codex.refText(displayValue(node.meta.pov)) },
      { key: 'story_date', label: t('colophon.when'), value: formatIsoDate(when.trim()) ?? when },
      { key: 'location', label: t('colophon.where'), value: displayValue(node.meta.location) },
    ];
    return list.filter((i) => i.value.trim());
  });
  const keys = $derived([...items.map((i) => i.key), ...(node.keywords.length ? ['keywords'] : [])]);
  const editable = $derived(!!onedit && hasWideMargin() && !deskRoom.tight);

  function onclick(e: MouseEvent) {
    const key = (e.target as Element).closest<HTMLElement>('[data-key]')?.dataset.key ?? keys[0];
    if (key) onedit?.(key);
  }
</script>

{#snippet list()}
  <dl class="colophon" data-testid="colophon">
    {#each items as item (item.key)}
      <div data-testid="colophon-item" data-key={item.key}>
        <dt>{item.label}</dt>
        <dd>{item.value}</dd>
      </div>
    {/each}
    {#if node.keywords.length}
      <div data-testid="colophon-item" data-key="keywords">
        <dt>{t('meta.keywords')}</dt>
        <dd class="kw">
          {#each node.keywords as kw, i (kw + i)}{#if i}<i aria-hidden="true">·</i><span class="visually-hidden">, </span>{/if}{kw}{/each}
        </dd>
      </div>
    {/if}
  </dl>
{/snippet}

{#if keys.length}
  {#if editable}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (a click on an item; the keys go to the button) -->
    <div class="colophon-edit" title={t('colophon.edit')} {onclick}>
      <button type="button" class="hit" data-testid="colophon-edit" aria-label={t('colophon.edit')}></button>
      {@render list()}
    </div>
  {:else}
    {@render list()}
  {/if}
{/if}

<style>
  .colophon {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 30px;
    margin: 0 0 30px;
    padding: 0;
  }
  .colophon div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  dt {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  dd {
    margin: 0;
    font-size: 14px;
    color: var(--ink-2);
    overflow-wrap: anywhere;
    transition: color 0.2s;
  }
  .kw i {
    font-style: normal;
    color: var(--ink-3);
    margin: 0 0.35em;
  }
  .colophon-edit {
    position: relative;
    width: fit-content;
    max-width: 100%;
    margin: -4px -6px 26px;
    padding: 4px 6px;
    cursor: pointer;
  }
  .hit {
    position: absolute;
    inset: 0;
    border-radius: var(--radius-btn);
    cursor: pointer;
  }
  .hit:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .colophon-edit .colophon {
    position: relative;
    margin: 0;
  }
  .colophon-edit .colophon div:hover dd {
    color: var(--ink);
  }
  @media (prefers-reduced-motion: reduce) {
    dd {
      transition: none;
    }
  }
</style>
