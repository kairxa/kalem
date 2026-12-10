<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import type { BinderNode } from '../../ipc';
  import { beatName, beatOf, beatPlaces, formatPercent } from '../../plot/beats';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { stats } from '../../stores/stats.svelte';
  import RowMenu, { type MenuChoice } from '../binder/RowMenu.svelte';

  let { node }: { node: BinderNode } = $props();

  let menu = $state(false);
  let chip = $state<HTMLButtonElement>();

  const structure = $derived(project.info?.plot.structure ?? null);
  const beat = $derived(beatOf(node));
  const def = $derived(structure && beat ? (structure.beats.find((b) => b.id === beat) ?? null) : null);
  const name = $derived(def && structure ? beatName(def, structure.template) : (beat ?? ''));
  const place = $derived.by(() => {
    if (!def || !structure || !binder.tree) return null;
    return beatPlaces(binder.tree, structure, stats.unit).find((p) => p.beat.id === def.id) ?? null;
  });
  const title = $derived(
    place && place.actual !== null
      ? t('editor.beatTitle', { beat: name, actual: formatPercent(place.actual), expected: formatPercent(place.expected) })
      : t('editor.beat', { beat: name }),
  );

  async function set(id: string | null) {
    const ok = await binder.setMeta(node.id, { meta: { beat: id } });
    if (!ok || id !== null) return;
    await tick();
    const a = document.activeElement;
    if (!a || a === document.body) editorSession.focus();
  }

  const choices = $derived.by((): MenuChoice[] => {
    if (!structure) return [];
    const list: MenuChoice[] = structure.beats.map((b) => ({
      id: b.id,
      label: beatName(b, structure.template),
      checked: b.id === beat,
      run: () => void set(b.id),
    }));
    if (beat && !def) list.push({ id: beat, label: beat, checked: true, run: () => void set(beat) });
    list.push({ id: 'none', label: t('editor.beatNone'), checked: !beat, run: () => void set(null) });
    return list;
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' && !menu) {
      e.preventDefault();
      menu = true;
    }
  }
</script>

{#if structure && beat}
  <span class="dot" aria-hidden="true"></span>
  <span class="wrap">
    <button
      class="chip c-fuji"
      class:unknown={!def}
      bind:this={chip}
      data-testid="beat-chip"
      data-beat={beat}
      aria-haspopup="menu"
      aria-expanded={menu}
      {title}
      onclick={() => (menu = !menu)}
      {onkeydown}
    >
      {name}
    </button>
    {#if menu}
      <RowMenu
        label={t('editor.beatMenu')}
        testid="beat-menu"
        align="left"
        open="beat"
        items={[{ kind: 'group', id: 'beat', label: t('editor.beatMenu'), value: name, swatch: 'dot', choices }]}
        onclose={(reason) => {
          menu = false;
          if (reason === 'scroll') return;
          if (chip?.isConnected) chip.focus();
          else editorSession.focus();
        }}
      />
    {/if}
  </span>
{/if}

<style>
  .dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  .wrap {
    position: relative;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    padding: 1px 9px;
    margin: -2px 0;
    border: 1px solid color-mix(in oklch, var(--c) 32%, transparent);
    border-radius: var(--radius-pill);
    color: var(--c);
    letter-spacing: 0.04em;
    text-transform: none;
    font-size: 12px;
    transition: border-color 0.2s;
  }
  .chip:hover,
  .chip[aria-expanded='true'] {
    border-color: var(--c);
  }
  .chip:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .chip.unknown {
    color: var(--ink-3);
    border-color: var(--line);
  }
  @media (prefers-reduced-motion: reduce) {
    .chip {
      transition: none;
    }
  }
</style>
