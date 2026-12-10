<script lang="ts">
  import { t } from '../../i18n';
  import type { SketchDoc } from '../../ipc/types/SketchDoc';
  import type { SketchLayerId } from '../../ipc/types/SketchLayerId';
  import { SKETCH_PALETTE } from '../../storyboard/sketch';
  import Icon from '../ui/Icon.svelte';

  let {
    doc,
    activeLayer,
    showGuides,
    dimPaper,
    penMode,
    onselectlayer,
    ontogglevisible,
    onsetopacity,
    ontoggleunderlay,
    onclearunderlay,
    ontoggleguides,
    ontoggledim,
    ontogglepenmode,
    onfitzoom,
    onclose,
  }: {
    doc: SketchDoc;
    activeLayer: SketchLayerId;
    showGuides: boolean;
    dimPaper: boolean;
    penMode: boolean;
    onselectlayer: (layer: SketchLayerId) => void;
    ontogglevisible: (layer: SketchLayerId) => void;
    onsetopacity: (opacity: number) => void;
    ontoggleunderlay: () => void;
    onclearunderlay: () => void;
    ontoggleguides: () => void;
    ontoggledim: () => void;
    ontogglepenmode: () => void;
    onfitzoom: () => void;
    onclose: () => void;
  } = $props();

  const OPACITY_STEPS = [30, 50, 70, 100] as const;

  function eyeLabel(layer: SketchLayerId, visible: boolean): string {
    const name = layer === 'rough' ? t('storyboard.sketchLayerRough') : t('storyboard.sketchLayerInk');
    return visible ? t('storyboard.sketchHideLayer', { layer: name }) : t('storyboard.sketchShowLayer', { layer: name });
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="sk-sheet-backdrop" onclick={onclose} data-testid="sketch-phone-sheet-backdrop">
  <div
    class="sk-phone-sheet"
    role="dialog"
    tabindex="-1"
    aria-label={t('storyboard.sketchLayersLabel')}
    data-testid="sketch-phone-layer-sheet"
    onclick={(e) => e.stopPropagation()}
  >
    <div class="ps-head">
      <strong>{t('storyboard.sketchLayersLabel')}</strong>
      <button type="button" class="ps-close" aria-label={t('storyboard.close')} onclick={onclose}>×</button>
    </div>

    <div class="ps-layers">
      <div class="ps-row" class:active={activeLayer === 'ink'}>
        <button
          type="button"
          class="ps-pick"
          aria-pressed={activeLayer === 'ink'}
          data-testid="sketch-phone-layer-ink"
          onclick={() => onselectlayer('ink')}
        >
          <span class="ps-dot ink-dot"></span>
          <span>{t('storyboard.sketchLayerInk')}</span>
        </button>
        <button
          type="button"
          class="ps-eye"
          aria-label={eyeLabel('ink', doc.layers.ink.visible)}
          aria-pressed={doc.layers.ink.visible}
          data-testid="sketch-phone-eye-ink"
          onclick={() => ontogglevisible('ink')}
        ><Icon name={doc.layers.ink.visible ? 'eye' : 'eyeOff'} size={16} /></button>
      </div>

      <div class="ps-row" class:active={activeLayer === 'rough'}>
        <button
          type="button"
          class="ps-pick"
          aria-pressed={activeLayer === 'rough'}
          data-testid="sketch-phone-layer-rough"
          onclick={() => onselectlayer('rough')}
        >
          <span class="ps-dot" style:background={SKETCH_PALETTE.blue}></span>
          <span>{t('storyboard.sketchLayerRough')}</span>
        </button>
        <button
          type="button"
          class="ps-eye"
          aria-label={eyeLabel('rough', doc.layers.rough.visible)}
          aria-pressed={doc.layers.rough.visible}
          data-testid="sketch-phone-eye-rough"
          onclick={() => ontogglevisible('rough')}
        ><Icon name={doc.layers.rough.visible ? 'eye' : 'eyeOff'} size={16} /></button>
      </div>

      <div class="ps-opacity" role="group" aria-label={t('storyboard.sketchRoughOpacity')}>
        <span class="ps-sub">{t('storyboard.sketchRoughOpacity')}</span>
        <div class="ps-steps">
          {#each OPACITY_STEPS as pct (pct)}
            <button
              type="button"
              class="ps-chip"
              class:active={doc.layers.rough.opacity === pct}
              aria-pressed={doc.layers.rough.opacity === pct}
              data-testid={`sketch-phone-opacity-${pct}`}
              onclick={() => onsetopacity(pct)}
            >{pct}%</button>
          {/each}
        </div>
      </div>

      {#if doc.underlay}
        <div class="ps-row">
          <span class="ps-ref"><Icon name="image" size={14} /><span>{t('storyboard.sketchUnderlay')}</span></span>
          <button
            type="button"
            class="ps-eye"
            aria-label={t('storyboard.sketchUnderlay')}
            aria-pressed={doc.underlay_visible}
            onclick={ontoggleunderlay}
          ><Icon name={doc.underlay_visible ? 'eye' : 'eyeOff'} size={16} /></button>
          <button type="button" class="ps-chip" onclick={() => { onclearunderlay(); onclose(); }}>
            {t('storyboard.sketchClearUnderlay')}
          </button>
        </div>
      {/if}
    </div>

    <div class="ps-toggles">
      <button type="button" class="ps-chip" class:active={showGuides} aria-pressed={showGuides} onclick={ontoggleguides}>
        {t('storyboard.sketchGuides')}
      </button>
      <button type="button" class="ps-chip" class:active={dimPaper} aria-pressed={dimPaper} onclick={ontoggledim}>
        {t('storyboard.sketchDimPaper')}
      </button>
      <button
        type="button"
        class="ps-chip"
        class:active={penMode}
        aria-pressed={penMode}
        data-testid="sketch-phone-pen-mode"
        onclick={ontogglepenmode}
      >
        {penMode ? t('storyboard.sketchPenModeOn') : t('storyboard.sketchPenModeOff')}
      </button>
      <button type="button" class="ps-chip" onclick={() => { onfitzoom(); onclose(); }}>
        {t('storyboard.sketchZoomFit')}
      </button>
    </div>
  </div>
</div>

<style>
  .sk-sheet-backdrop {
    position: absolute;
    inset: 0;
    z-index: 30;
    background: color-mix(in oklch, var(--shadow) 45%, transparent);
    display: flex;
    align-items: flex-end;
  }
  .sk-phone-sheet {
    width: 100%;
    background: var(--bg-raise);
    border-top: 1px solid var(--line);
    border-radius: 12px 12px 0 0;
    padding: 12px 14px calc(12px + env(safe-area-inset-bottom, 0px));
    display: flex;
    flex-direction: column;
    gap: 10px;
    color: var(--ink);
  }
  .ps-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.85rem;
  }
  .ps-close {
    border: 0;
    background: transparent;
    color: var(--ink-2);
    width: 36px;
    height: 36px;
    border-radius: var(--radius-lg);
    font: inherit;
    font-size: 1.2rem;
    cursor: pointer;
  }
  .ps-layers {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ps-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 3px 6px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--line);
    background: var(--bg);
  }
  .ps-row.active {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: color-mix(in oklch, var(--akari) 12%, var(--bg));
  }
  .ps-pick,
  .ps-ref {
    flex: 1;
    min-height: 40px;
    border: 0;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 0.84rem;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 0 6px;
    text-align: left;
    cursor: pointer;
  }
  .ps-eye {
    width: 40px;
    height: 40px;
    border: 0;
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .ps-dot {
    width: 9px;
    height: 9px;
    border-radius: 999px;
    flex-shrink: 0;
  }
  .ink-dot {
    background: var(--ink);
  }
  .ps-opacity {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 4px 2px;
  }
  .ps-sub {
    font-size: 0.74rem;
    color: var(--ink-3);
  }
  .ps-steps,
  .ps-toggles {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .ps-chip {
    min-height: 38px;
    padding: 6px 11px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
  }
  .ps-chip.active {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: color-mix(in oklch, var(--akari) 14%, var(--bg));
  }
  .ps-pick:focus-visible,
  .ps-eye:focus-visible,
  .ps-chip:focus-visible,
  .ps-close:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
