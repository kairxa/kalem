<script lang="ts">
  import { nodeLabel } from '../../../codex/pinboard-geometry';
  import { portraitMonogram, portraitPosition, portraitSrc } from '../../../codex/portrait';
  import { t } from '../../../i18n';
  import type { BoardNode, CodexEntry } from '../../../ipc';
  import { assets } from '../../../stores/assets.svelte';
  import { resolveBoardEntry } from '../../../stores/boards.svelte';
  import { inkOf } from '../../../stores/codex.svelte';
  import Icon from '../../ui/Icon.svelte';

  interface Props {
    node: BoardNode;
    entries: readonly CodexEntry[];
    selected: boolean;
    dimmed: boolean;
    dragging: boolean;
    isTouchForm: boolean;
    isReducedMotion: boolean;
    zoom: number;
    onPointerDown: (e: PointerEvent, node: BoardNode) => void;
    onStartDrag: (e: PointerEvent, node: BoardNode) => void;
    onClick: (node: BoardNode) => void;
    onOpenFolio: (entryId: string) => void;
    onEditNote: (node: BoardNode) => void;
    onKeydown: (e: KeyboardEvent, node: BoardNode) => void;
  }

  let {
    node,
    entries,
    selected,
    dimmed,
    dragging,
    isTouchForm,
    isReducedMotion,
    zoom,
    onPointerDown,
    onStartDrag,
    onClick,
    onOpenFolio,
    onEditNote,
    onKeydown,
  }: Props = $props();

  const handleSize = $derived(Math.round(44 / Math.max(0.3, zoom)));
</script>

{#if node.type === 'file'}
  {@const entry = resolveBoardEntry(node, entries)}
  {@const pic = entry ? portraitSrc(entry.portrait, assets.version) : null}
  {@const mono = entry ? portraitMonogram(entry) : { glyph: '·', cjk: false }}
  <div
    class="pb-node-shell"
    style:left="{node.x}px"
    style:top="{node.y}px"
    style:width="{node.width}px"
    style:height="{node.height}px"
  >
    <button
      type="button"
      class="pb-node pb-card c-{entry ? inkOf(entry) : 'nezumi'}"
      class:is-selected={selected}
      class:is-dim={dimmed}
      class:is-dragging={dragging}
      class:reduced-motion={isReducedMotion}
      data-testid="pb-card"
      data-node-id={node.id}
      data-entry-id={entry?.id ?? node.kalemId ?? ''}
      aria-pressed={selected}
      onpointerdown={(e) => onPointerDown(e, node)}
      onclick={() => onClick(node)}
      ondblclick={() => entry && onOpenFolio(entry.id)}
      onkeydown={(e) => onKeydown(e, node)}
    >
      <span class="pb-art" class:has-photo={!!pic} aria-hidden="true">
        {#if pic && entry}
          <img
            src={pic}
            alt=""
            style:object-position={portraitPosition(entry.portrait_focus)}
            loading="lazy"
            decoding="async"
          />
        {:else}
          <span class="pb-mono" class:cjk={mono.cjk}>{mono.glyph}</span>
        {/if}
      </span>
      <span class="pb-card-text">
        <span class="pb-card-title">{nodeLabel(node, entries)}</span>
        {#if entry?.summary}
          <span class="pb-card-sub">{entry.summary}</span>
        {:else if !entry}
          <span class="pb-card-sub">{t('pinboard.missingEntry')}</span>
        {/if}
      </span>
    </button>
    {#if isTouchForm}
      <button
        type="button"
        class="pb-drag-handle"
        data-testid="pb-drag-handle"
        aria-label={t('pinboard.dragCard')}
        style:width="{handleSize}px"
        style:height="{handleSize}px"
        onpointerdown={(e) => onStartDrag(e, node)}
      >
        <Icon name="grip" size={14} />
      </button>
    {/if}
  </div>
{:else if node.type === 'text'}
  <div
    class="pb-node-shell"
    style:left="{node.x}px"
    style:top="{node.y}px"
    style:width="{node.width}px"
    style:min-height="{node.height}px"
  >
    <button
      type="button"
      class="pb-node pb-note"
      class:has-handle={isTouchForm}
      class:is-selected={selected}
      class:is-dim={dimmed}
      class:is-dragging={dragging}
      class:reduced-motion={isReducedMotion}
      data-testid="pb-note"
      data-node-id={node.id}
      aria-pressed={selected}
      onpointerdown={(e) => onPointerDown(e, node)}
      onclick={() => onClick(node)}
      ondblclick={() => onEditNote(node)}
      onkeydown={(e) => onKeydown(e, node)}
    >
      <span class="note-kicker">{t('pinboard.noteKicker')}</span>
      <span class="note-body">{node.text}</span>
    </button>
    {#if isTouchForm}
      <button
        type="button"
        class="pb-drag-handle"
        data-testid="pb-drag-handle"
        aria-label={t('pinboard.dragCard')}
        style:width="{handleSize}px"
        style:height="{handleSize}px"
        onpointerdown={(e) => onStartDrag(e, node)}
      >
        <Icon name="grip" size={14} />
      </button>
    {/if}
  </div>
{/if}

<style>
  .pb-node-shell {
    position: absolute;
  }
  .pb-node {
    width: 100%;
    height: 100%;
    text-align: left;
    cursor: grab;
    transition:
      border-color 200ms var(--ease),
      background-color 200ms var(--ease),
      box-shadow 200ms var(--ease),
      transform 200ms var(--ease);
  }
  .pb-node.reduced-motion {
    transition: none;
  }
  .pb-node:hover:not(.is-dragging) {
    border-color: var(--ink-3);
    transform: translateY(-2px);
  }
  .pb-node.is-dragging {
    cursor: grabbing;
    z-index: 3;
  }
  .pb-node:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .pb-card {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 0;
    border-radius: var(--radius-card);
    border: 1px solid var(--line-soft);
    background: var(--bg-raise);
    color: var(--ink);
    overflow: hidden;
    box-shadow: 0 10px 22px -15px var(--shadow);
  }
  .pb-card.is-selected {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .pb-card.is-dim {
    background: var(--bg);
    border-color: var(--line-soft);
    box-shadow: none;
  }
  .pb-card.is-dim .pb-art {
    opacity: 0.45;
  }
  .pb-card.is-dim .pb-card-title,
  .pb-card.is-dim .pb-card-sub {
    color: var(--ink-3);
  }
  .pb-art {
    position: absolute;
    inset: 0 0 auto 0;
    height: 58%;
    pointer-events: none;
    -webkit-mask-image: linear-gradient(to bottom, var(--ink) 44%, transparent 100%);
    mask-image: linear-gradient(to bottom, var(--ink) 44%, transparent 100%);
    display: flex;
    align-items: center;
    justify-content: center;
    background: color-mix(in oklch, var(--c, var(--kaki)) 18%, var(--bg-hover));
  }
  .pb-art.has-photo {
    background: transparent;
  }
  .pb-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .pb-mono {
    font-family: var(--serif);
    font-size: 32px;
    font-weight: 400;
    letter-spacing: 0.1em;
    color: color-mix(in oklch, var(--c, var(--kaki)) 78%, var(--ink));
    margin-bottom: 12px;
    user-select: none;
  }
  .pb-mono.cjk {
    font-size: 34px;
    letter-spacing: 0;
  }
  .pb-card-text {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding: 0 11px 11px;
    gap: 4px;
  }
  .pb-card-title {
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 400;
    line-height: 1.2;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pb-card-sub {
    font-size: 11.5px;
    line-height: 1.38;
    color: var(--ink-2);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .pb-note {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px 12px;
    border-radius: 4px;
    border: 1px solid color-mix(in oklch, var(--kuchiba) 34%, var(--line));
    border-top: 2px solid var(--kuchiba);
    background: color-mix(in oklch, var(--kuchiba) 7%, var(--bg-raise));
    color: var(--ink);
    box-shadow: 0 10px 22px -15px var(--shadow);
  }
  .pb-note.has-handle {
    padding-right: 48px;
  }
  .pb-note.is-selected {
    border-color: var(--akari);
    border-top-color: var(--akari);
  }
  .pb-note.is-dim {
    background: var(--bg);
    border-color: var(--line-soft);
    border-top-color: var(--line);
    box-shadow: none;
  }
  .pb-note.is-dim .note-kicker,
  .pb-note.is-dim .note-body {
    color: var(--ink-3);
  }
  .note-kicker {
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--kuchiba);
  }
  .note-body {
    font-size: 12px;
    line-height: 1.46;
    color: var(--ink);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .pb-drag-handle {
    position: absolute;
    top: 2px;
    right: 2px;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border: 0;
    border-radius: var(--radius-lg);
    background: transparent;
    color: var(--ink-3);
    cursor: grab;
    touch-action: none;
    transition: background-color 0.15s var(--ease), color 0.15s var(--ease);
  }
  .pb-drag-handle:active,
  .pb-drag-handle:focus-visible {
    background: color-mix(in oklch, var(--bg-drawer) 74%, transparent);
    color: var(--ink);
  }
  .c-kaki { --c: var(--kaki); }
  .c-koke { --c: var(--koke); }
  .c-ai { --c: var(--ai); }
  .c-fuji { --c: var(--fuji); }
  .c-kuchiba { --c: var(--kuchiba); }
  .c-seiji { --c: var(--seiji); }
  .c-nezumi { --c: var(--nezumi); }
</style>
