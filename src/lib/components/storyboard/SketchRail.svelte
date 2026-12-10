<script lang="ts">
  import { t } from '../../i18n';
  import type { SketchColor } from '../../ipc/types/SketchColor';
  import type { SketchDoc } from '../../ipc/types/SketchDoc';
  import type { SketchLayerId } from '../../ipc/types/SketchLayerId';
  import type { SketchSize } from '../../ipc/types/SketchSize';
  import { SKETCH_PALETTE } from '../../storyboard/sketch';
  import Icon, { type IconName } from '../ui/Icon.svelte';
  import type { SketchTool } from './SketchCanvas.svelte';

  let {
    tool,
    activeLayer,
    color,
    size,
    doc,
    roughOpacityPreview,
    railPop,
    onselecttool,
    onselectlayer,
    ontogglelayervisible,
    onopacitypreview,
    onopacitycommit,
    onrailpop,
    ontoggleunderlay,
    onselectcolor,
    onselectsize,
  }: {
    tool: SketchTool;
    activeLayer: SketchLayerId;
    color: SketchColor;
    size: SketchSize;
    doc: SketchDoc | null;
    roughOpacityPreview: number | null;
    railPop: 'opacity' | 'color' | 'size' | null;
    onselecttool: (next: SketchTool) => void;
    onselectlayer: (next: SketchLayerId) => void;
    ontogglelayervisible: (layer: SketchLayerId) => void;
    onopacitypreview: (val: number | null) => void;
    onopacitycommit: (val: number) => void;
    onrailpop: (next: 'opacity' | 'color' | 'size' | null) => void;
    ontoggleunderlay: () => void;
    onselectcolor: (next: SketchColor) => void;
    onselectsize: (next: SketchSize) => void;
  } = $props();

  const TOOLS: readonly { id: SketchTool; icon: IconName; key: string }[] = [
    { id: 'pen', icon: 'pen', key: 'P' },
    { id: 'eraser', icon: 'eraser', key: 'E' },
    { id: 'box', icon: 'frameBox', key: 'B' },
    { id: 'knife', icon: 'knife', key: 'K' },
  ];
  const COLORS: readonly { id: SketchColor; key: string }[] = [
    { id: 'black', key: '1' },
    { id: 'blue', key: '2' },
    { id: 'gray', key: '3' },
    { id: 'red', key: '4' },
  ];
  const SIZES: readonly SketchSize[] = ['fine', 'med', 'bold'];
  const OPACITY_STEPS = [30, 50, 70, 100] as const;

  let popTop = $state(240);

  function togglePop(kind: 'opacity' | 'color' | 'size', el: HTMLElement): void {
    if (railPop === kind) {
      onrailpop(null);
      return;
    }
    const rect = el.getBoundingClientRect();
    const maxTop = Math.max(52, window.innerHeight - 140);
    popTop = Math.round(Math.min(maxTop, Math.max(52, rect.top)));
    onrailpop(kind);
  }

  const displayedOpacity = $derived(roughOpacityPreview ?? doc?.layers.rough.opacity ?? 70);

  function toolLabel(id: SketchTool): string {
    if (id === 'pen') return t('storyboard.sketchToolPen');
    if (id === 'eraser') return t('storyboard.sketchToolEraser');
    if (id === 'box') return t('storyboard.sketchToolBox');
    return t('storyboard.sketchToolKnife');
  }

  function toolTitle(id: SketchTool, key: string): string {
    if (id === 'knife') return `${toolLabel(id)} (${key}) — ${t('storyboard.sketchToolKnifeHint')}`;
    if (id === 'box') return `${toolLabel(id)} (${key}) — ${t('storyboard.sketchToolBoxHint')}`;
    return `${toolLabel(id)} (${key})`;
  }

  function colorLabel(id: SketchColor): string {
    if (id === 'black') return t('storyboard.sketchColorBlack');
    if (id === 'blue') return t('storyboard.sketchColorBlue');
    if (id === 'gray') return t('storyboard.sketchColorGray');
    return t('storyboard.sketchColorRed');
  }

  function sizeLabel(id: SketchSize): string {
    if (id === 'fine') return t('storyboard.sketchSizeFine');
    if (id === 'med') return t('storyboard.sketchSizeMed');
    return t('storyboard.sketchSizeBold');
  }

  function eyeLabel(layer: SketchLayerId, visible: boolean): string {
    const name = layer === 'rough' ? t('storyboard.sketchLayerRough') : t('storyboard.sketchLayerInk');
    return visible ? t('storyboard.sketchHideLayer', { layer: name }) : t('storyboard.sketchShowLayer', { layer: name });
  }
</script>

<aside class="sk-rail desktop-only" aria-label={t('storyboard.sketchTools')}>
  <div class="rail-tools" role="group" aria-label={t('storyboard.sketchTools')}>
    {#each TOOLS as item (item.id)}
      <button
        type="button"
        class="tool-tile"
        class:active={tool === item.id}
        aria-label={toolLabel(item.id)}
        aria-pressed={tool === item.id}
        title={toolTitle(item.id, item.key)}
        data-testid={`sketch-tool-${item.id}`}
        onclick={() => onselecttool(item.id)}
      >
        <Icon name={item.icon} size={17} />
        <span class="tool-key" aria-hidden="true">{item.key}</span>
      </button>
    {/each}
  </div>

  {#if doc}
    <span class="rail-div" aria-hidden="true"></span>
    <div class="layer-stack" role="group" aria-label={t('storyboard.sketchLayersLabel')}>
      <div class="layer-row" class:active={activeLayer === 'ink'} class:is-hidden={!doc.layers.ink.visible}>
        <button
          type="button"
          class="layer-pick"
          aria-pressed={activeLayer === 'ink'}
          title={t('storyboard.sketchLayerInkHint')}
          data-testid="sketch-layer-ink"
          onclick={() => onselectlayer('ink')}
        >
          <span class="ldot ink-dot" aria-hidden="true"></span>
          <span>{t('storyboard.sketchLayerInk')}</span>
        </button>
        <button
          type="button"
          class="layer-eye"
          aria-label={eyeLabel('ink', doc.layers.ink.visible)}
          title={eyeLabel('ink', doc.layers.ink.visible)}
          aria-pressed={doc.layers.ink.visible}
          data-testid="sketch-layer-ink-eye"
          onclick={() => ontogglelayervisible('ink')}
        ><Icon name={doc.layers.ink.visible ? 'eye' : 'eyeOff'} size={13} /></button>
      </div>

      <div class="layer-row" class:active={activeLayer === 'rough'} class:is-hidden={!doc.layers.rough.visible}>
        <button
          type="button"
          class="layer-pick"
          aria-pressed={activeLayer === 'rough'}
          title={t('storyboard.sketchLayerRoughHint')}
          data-testid="sketch-layer-rough"
          onclick={() => onselectlayer('rough')}
        >
          <span class="ldot" style:background={SKETCH_PALETTE.blue} aria-hidden="true"></span>
          <span>{t('storyboard.sketchLayerRough')}</span>
        </button>
        <button
          type="button"
          class="layer-eye"
          aria-label={eyeLabel('rough', doc.layers.rough.visible)}
          title={eyeLabel('rough', doc.layers.rough.visible)}
          aria-pressed={doc.layers.rough.visible}
          data-testid="sketch-layer-rough-eye"
          onclick={() => ontogglelayervisible('rough')}
        ><Icon name={doc.layers.rough.visible ? 'eye' : 'eyeOff'} size={13} /></button>
      </div>

      <div class="opacity-wrap">
        <button
          type="button"
          class="opacity-btn"
          aria-expanded={railPop === 'opacity'}
          aria-label={`${displayedOpacity}% — ${t('storyboard.sketchRoughOpacity')}`}
          title={`${t('storyboard.sketchRoughOpacity')} (${displayedOpacity}%)`}
          data-testid="sketch-rough-opacity-btn"
          onclick={(e) => togglePop('opacity', e.currentTarget)}
        >
          <span class="opacity-bar" aria-hidden="true"><span style:width={`${displayedOpacity}%`}></span></span>
          <span>{displayedOpacity}%</span>
        </button>
        {#if railPop === 'opacity'}
          <div class="rail-pop opacity-pop" style:top={`${popTop}px`} role="dialog" aria-label={t('storyboard.sketchRoughOpacity')} data-testid="sketch-rough-opacity-pop">
            <div class="pop-head">
              <span>{t('storyboard.sketchRoughOpacity')}</span>
              <strong>{displayedOpacity}%</strong>
            </div>
            <input
              type="range"
              min="10"
              max="100"
              step="5"
              class="sk-range"
              aria-label={t('storyboard.sketchRoughOpacity')}
              value={displayedOpacity}
              oninput={(e) => onopacitypreview(Number((e.currentTarget as HTMLInputElement).value))}
              onchange={(e) => {
                const v = Number((e.currentTarget as HTMLInputElement).value);
                onopacitypreview(null);
                onopacitycommit(v);
              }}
            />
            <div class="pop-steps">
              {#each OPACITY_STEPS as pct (pct)}
                <button
                  type="button"
                  class="step-chip"
                  class:active={displayedOpacity === pct}
                  onclick={() => {
                    onopacitypreview(null);
                    onopacitycommit(pct);
                  }}
                >{pct}%</button>
              {/each}
            </div>
          </div>
        {/if}
      </div>

      {#if doc.underlay}
        <div class="layer-row ref-row" class:is-hidden={!doc.underlay_visible} data-testid="sketch-underlay-controls">
          <span class="layer-ref" title={t('storyboard.sketchUnderlay')}>
            <Icon name="image" size={12} />
            <span>{t('storyboard.sketchRefShort')}</span>
          </span>
          <button
            type="button"
            class="layer-eye"
            aria-label={t('storyboard.sketchUnderlay')}
            title={t('storyboard.sketchUnderlay')}
            aria-pressed={doc.underlay_visible}
            data-testid="sketch-underlay-eye"
            onclick={ontoggleunderlay}
          ><Icon name={doc.underlay_visible ? 'eye' : 'eyeOff'} size={13} /></button>
        </div>
      {/if}
    </div>
  {/if}

  <span class="rail-div" aria-hidden="true"></span>

  <div class="swatches full-height-only" role="group" aria-label={t('storyboard.sketchInkColors')}>
    {#each COLORS as c (c.id)}
      <button
        type="button"
        class="swatch"
        class:active={color === c.id && tool === 'pen'}
        class:remembered={color === c.id && tool !== 'pen'}
        aria-label={colorLabel(c.id)}
        aria-pressed={color === c.id}
        title={`${colorLabel(c.id)} (${c.key})`}
        data-testid={`sketch-color-${c.id}`}
        style:background={SKETCH_PALETTE[c.id]}
        onclick={() => onselectcolor(c.id)}
      ></button>
    {/each}
  </div>

  <span class="rail-div full-height-only" aria-hidden="true"></span>

  <div class="sizes full-height-only" role="group" aria-label={t('storyboard.sketchSizes')}>
    {#each SIZES as s (s)}
      <button
        type="button"
        class="size-btn"
        class:active={size === s && tool === 'pen'}
        class:remembered={size === s && tool !== 'pen'}
        aria-label={sizeLabel(s)}
        aria-pressed={size === s}
        title={`${sizeLabel(s)} ([ / ])`}
        data-testid={`sketch-size-${s}`}
        onclick={() => onselectsize(s)}
      >
        <span class={`dot dot-${s}`}></span>
      </button>
    {/each}
  </div>

  <div class="compact-height-only">
    <div class="compact-wrap">
      <button
        type="button"
        class="swatch"
        class:active={tool === 'pen'}
        class:remembered={tool !== 'pen'}
        aria-label={t('storyboard.sketchInkColors')}
        aria-expanded={railPop === 'color'}
        style:background={SKETCH_PALETTE[color]}
        onclick={(e) => togglePop('color', e.currentTarget)}
      ></button>
      {#if railPop === 'color'}
        <div class="rail-pop compact-row" style:top={`${popTop}px`} role="group" aria-label={t('storyboard.sketchInkColors')}>
          {#each COLORS as c (c.id)}
            <button
              type="button"
              class="swatch"
              class:active={color === c.id}
              aria-label={colorLabel(c.id)}
              style:background={SKETCH_PALETTE[c.id]}
              onclick={() => {
                onselectcolor(c.id);
                onrailpop(null);
              }}
            ></button>
          {/each}
        </div>
      {/if}
    </div>
    <div class="compact-wrap">
      <button
        type="button"
        class="size-btn active"
        aria-label={t('storyboard.sketchSizes')}
        aria-expanded={railPop === 'size'}
        onclick={(e) => togglePop('size', e.currentTarget)}
      ><span class={`dot dot-${size}`}></span></button>
      {#if railPop === 'size'}
        <div class="rail-pop compact-row" style:top={`${popTop}px`} role="group" aria-label={t('storyboard.sketchSizes')}>
          {#each SIZES as s (s)}
            <button
              type="button"
              class="size-btn"
              class:active={size === s}
              aria-label={sizeLabel(s)}
              onclick={() => {
                onselectsize(s);
                onrailpop(null);
              }}
            ><span class={`dot dot-${s}`}></span></button>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</aside>

<style>
  .sk-rail {
    width: 84px;
    flex-shrink: 0;
    border-right: 1px solid var(--line);
    background: var(--bg-rail);
    padding: 10px 4px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    overflow-y: auto;
    overflow-x: visible;
    position: relative;
    z-index: 10;
  }
  .rail-tools {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    width: 100%;
  }
  .tool-tile {
    position: relative;
    width: 46px;
    height: 36px;
    border: 1px solid transparent;
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
    transition: background-color 0.12s ease, border-color 0.12s ease, color 0.12s ease;
  }
  .tool-tile:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .tool-tile.active {
    background: color-mix(in oklch, var(--akari) 15%, var(--bg));
    border-color: color-mix(in oklch, var(--akari) 52%, transparent);
    color: var(--ink);
  }
  .tool-key {
    position: absolute;
    right: 4px;
    bottom: 2px;
    font-size: 0.625rem;
    line-height: 1;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .tool-tile.active .tool-key {
    color: var(--akari);
  }
  .rail-div {
    width: 42px;
    height: 1px;
    background: var(--line);
    flex-shrink: 0;
  }
  .layer-stack {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .layer-row {
    display: flex;
    align-items: center;
    border-radius: var(--radius-btn);
    border: 1px solid transparent;
    padding-left: 2px;
    transition: background-color 0.12s ease, border-color 0.12s ease;
  }
  .layer-row.active {
    background: color-mix(in oklch, var(--akari) 14%, var(--bg));
    border-color: color-mix(in oklch, var(--akari) 48%, transparent);
  }
  .layer-row.is-hidden .layer-pick,
  .layer-row.is-hidden .layer-ref {
    opacity: 0.55;
    text-decoration: line-through;
  }
  .layer-pick,
  .layer-ref {
    flex: 1 1 auto;
    min-width: 0;
    min-height: 26px;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 0.6875rem;
    font-weight: 500;
    padding: 0 1px 0 2px;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    white-space: nowrap;
    cursor: pointer;
    text-align: left;
  }
  .layer-ref {
    cursor: default;
  }
  .layer-row.active .layer-pick {
    color: var(--ink);
  }
  .layer-eye {
    width: 24px;
    height: 26px;
    flex-shrink: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-3);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
  }
  .layer-eye:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .ldot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    flex-shrink: 0;
  }
  .ink-dot {
    background: var(--ink);
  }
  .opacity-wrap,
  .compact-wrap {
    position: relative;
    width: 100%;
    display: flex;
    justify-content: center;
  }
  .opacity-btn {
    width: 100%;
    min-height: 24px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-3);
    font: inherit;
    font-size: 0.65rem;
    font-variant-numeric: tabular-nums;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 0 5px;
    cursor: pointer;
  }
  .opacity-btn:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .opacity-bar {
    flex: 1;
    height: 3px;
    border-radius: 999px;
    background: var(--line);
    overflow: hidden;
  }
  .opacity-bar > span {
    display: block;
    height: 100%;
    background: var(--akari);
  }
  .rail-pop {
    position: fixed;
    left: 90px;
    z-index: 30;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    padding: 9px 11px;
    box-shadow: 0 8px 24px color-mix(in oklch, var(--shadow) 34%, transparent);
    color: var(--ink);
  }
  .opacity-pop {
    width: 196px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .pop-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.74rem;
    color: var(--ink-2);
  }
  .pop-steps {
    display: flex;
    gap: 4px;
  }
  .step-chip {
    flex: 1;
    min-height: 24px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink-2);
    font: inherit;
    font-size: 0.7rem;
    cursor: pointer;
  }
  .step-chip.active {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: color-mix(in oklch, var(--akari) 15%, var(--bg));
    color: var(--ink);
  }
  .sk-range {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: 18px;
    background: transparent;
    cursor: pointer;
  }
  .sk-range::-webkit-slider-runnable-track {
    height: 3px;
    border-radius: 999px;
    background: var(--line);
  }
  .sk-range::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 12px;
    height: 12px;
    margin-top: -4.5px;
    border-radius: 999px;
    background: var(--akari);
    border: 1.5px solid var(--bg);
  }
  .swatches {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    justify-items: center;
  }
  .swatch {
    width: 21px;
    height: 21px;
    border-radius: 999px;
    border: 1.5px solid var(--ink-3);
    cursor: pointer;
    padding: 0;
    transition: transform 0.12s ease, box-shadow 0.12s ease;
  }
  .swatch:hover {
    transform: scale(1.08);
  }
  .swatch.active {
    border-color: var(--akari);
    box-shadow: 0 0 0 2px var(--bg-rail), 0 0 0 4px var(--akari);
  }
  .swatch.remembered {
    box-shadow: 0 0 0 2px var(--bg-rail), 0 0 0 3.2px color-mix(in oklch, var(--akari) 65%, transparent);
  }
  .sizes {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    width: 100%;
  }
  .size-btn {
    width: 44px;
    height: 26px;
    border: 1px solid transparent;
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
    transition: background-color 0.12s ease, border-color 0.12s ease, color 0.12s ease;
  }
  .size-btn:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .size-btn.active {
    background: color-mix(in oklch, var(--akari) 15%, var(--bg));
    border-color: color-mix(in oklch, var(--akari) 48%, transparent);
    color: var(--ink);
  }
  .size-btn.remembered {
    border-color: color-mix(in oklch, var(--akari) 38%, transparent);
    color: var(--ink);
  }
  .dot {
    border-radius: 999px;
    background: currentColor;
    display: inline-block;
  }
  .dot-fine {
    width: 4px;
    height: 4px;
  }
  .dot-med {
    width: 7px;
    height: 7px;
  }
  .dot-bold {
    width: 11px;
    height: 11px;
  }
  .compact-height-only {
    display: none;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: 100%;
  }
  .compact-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tool-tile:focus-visible,
  .layer-pick:focus-visible,
  .layer-eye:focus-visible,
  .opacity-btn:focus-visible,
  .step-chip:focus-visible,
  .swatch:focus-visible,
  .size-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  @media (max-height: 680px) {
    .full-height-only {
      display: none !important;
    }
    .compact-height-only {
      display: flex;
    }
  }
  @media (max-width: 719px) {
    .desktop-only {
      display: none !important;
    }
  }
</style>
