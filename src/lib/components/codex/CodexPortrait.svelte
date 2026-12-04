<script lang="ts">
  import { entryKey } from '../../codex/kinds';
  import { portraitMonogram, portraitPosition, portraitSrc } from '../../codex/portrait';
  import type { CodexEntry } from '../../ipc';
  import { assets } from '../../stores/assets.svelte';
  import { codex, inkOf } from '../../stores/codex.svelte';
  import Icon from '../ui/Icon.svelte';

  let {
    entry,
    size = 'card',
    focus = undefined,
    decorative = false,
    contain = false,
    compact = false,
    onimgload = undefined,
  }: {
    entry: CodexEntry;
    size?: 'xs' | 'sm' | 'card' | 'folio';
    focus?: readonly [number, number] | null;
    decorative?: boolean;
    contain?: boolean;
    compact?: boolean;
    onimgload?: (width: number, height: number) => void;
  } = $props();

  const src = $derived(portraitSrc(entry.portrait, assets.version));
  const pos = $derived(portraitPosition(focus ?? entry.portrait_focus));
  const mono = $derived(portraitMonogram(entry));
  const ink = $derived(inkOf(entry));
  const missing = $derived(!!entry.portrait && !src);
  const matted = $derived(size === 'card' || (size === 'folio' && !contain));
</script>

<div
  class="plate s-{size} c-{ink}"
  class:has-img={!!src}
  class:is-matted={matted && !!src}
  class:is-contain={contain && !!src}
  class:is-compact={compact}
  class:is-empty={!src}
  class:is-missing={missing}
  data-testid="codex-portrait"
  data-has-image={src ? 'true' : 'false'}
>
  {#if src}
    {#if matted}
      <span class="img-mat">
        <img
          {src}
          alt={decorative ? '' : entry.title}
          style:object-position={contain ? '50% 50%' : pos}
          loading="lazy"
          decoding="async"
          onload={(e) => {
            const el = e.currentTarget as HTMLImageElement;
            if (el.naturalWidth > 0 && el.naturalHeight > 0) onimgload?.(el.naturalWidth, el.naturalHeight);
          }}
        />
      </span>
    {:else}
      <img
        {src}
        alt={decorative ? '' : entry.title}
        style:object-position={contain ? '50% 50%' : pos}
        loading="lazy"
        decoding="async"
        onload={(e) => {
          const el = e.currentTarget as HTMLImageElement;
          if (el.naturalWidth > 0 && el.naturalHeight > 0) onimgload?.(el.naturalWidth, el.naturalHeight);
        }}
      />
    {/if}
  {:else if size === 'xs'}
    <Icon name={codex.iconFor(entryKey(entry))} size={12} />
  {:else}
    <span class="mono" class:cjk={mono.cjk} aria-hidden="true">{mono.glyph}</span>
  {/if}
</div>

<style>
  .plate {
    position: relative;
    overflow: hidden;
    display: grid;
    place-items: center;
    flex: none;
    background: var(--bg-raise);
    box-shadow: 0 0 0 1px var(--line-soft) inset;
    user-select: none;
  }
  .plate.has-img:not(.is-matted)::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--ink) 14%, transparent);
    pointer-events: none;
  }
  .plate.s-xs.has-img::after {
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--c) 68%, transparent);
  }
  .plate.is-matted {
    padding: 8px;
    background: color-mix(in oklch, var(--c) 7%, var(--bg-raise));
  }
  .img-mat {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 2px;
    overflow: hidden;
  }
  .img-mat::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--ink) 16%, transparent);
    pointer-events: none;
  }
  .plate.is-empty {
    background: color-mix(in oklch, var(--c) 7%, var(--bg-raise));
  }
  .plate.s-card.is-empty::before {
    content: '';
    position: absolute;
    inset: 8px;
    border: 1px solid color-mix(in oklch, var(--c) 16%, transparent);
    border-radius: 2px;
    pointer-events: none;
  }
  .plate.s-folio.is-empty::before {
    content: '';
    position: absolute;
    inset: 10px;
    border: 1px solid color-mix(in oklch, var(--c) 16%, transparent);
    border-radius: 2px;
    pointer-events: none;
  }
  .plate.is-missing {
    background: color-mix(in oklch, var(--shu) 6%, var(--bg-raise));
  }
  .plate.is-contain {
    background: var(--bg-drawer);
  }
  .plate.is-contain img {
    object-fit: contain;
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .mono {
    font-family: var(--serif);
    font-style: italic;
    font-weight: 400;
    line-height: 1;
    color: color-mix(in oklch, var(--c) 78%, var(--ink-2));
    letter-spacing: 0.02em;
  }
  .mono.cjk {
    font-style: normal;
  }
  .s-xs {
    width: 20px;
    height: 20px;
    border-radius: 5px;
    color: var(--c);
  }
  .s-sm {
    width: 44px;
    height: 44px;
    border-radius: 6px;
  }
  .s-sm .mono {
    font-size: 18px;
  }
  .s-card {
    width: 100%;
    height: 128px;
    border-radius: 0;
    box-shadow: none;
  }
  .s-card.is-compact {
    aspect-ratio: auto;
    height: 92px;
  }
  .s-card .mono {
    font-size: 34px;
  }
  .s-card.is-compact .mono {
    font-size: 28px;
  }
  .s-folio {
    width: 100%;
    aspect-ratio: 6 / 5;
    border-radius: 3px;
    box-shadow:
      0 0 0 1px var(--line) inset,
      0 14px 32px -22px var(--shadow);
  }
  .s-folio .mono {
    font-size: 58px;
  }
</style>
