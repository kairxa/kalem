<script lang="ts">
  import { onDestroy } from 'svelte';
  import { t } from '../../i18n';
  import { isMobileOs, os } from '../../platform';
  import { craftLenses } from '../../stores/craftLenses.svelte';
  import { chapterFlow } from '../../stores/chapterFlow.svelte';
  import { drafting } from '../../stores/drafting.svelte';
  import { readAloud } from '../../stores/readAloud.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { sprint } from '../../stores/sprint.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { VeilScope } from '../../editor/extensions/veil';
  import Icon from '../ui/Icon.svelte';

  const reserveWindowControls = os !== 'mac' && !isMobileOs();
  let wrapEl = $state<HTMLElement>();

  const SCOPES: readonly { id: VeilScope; labelKey: 'veil.scopeLine' | 'veil.scopeParagraph' | 'veil.scopeFull' }[] = [
    { id: 'line', labelKey: 'veil.scopeLine' },
    { id: 'paragraph', labelKey: 'veil.scopeParagraph' },
    { id: 'full', labelKey: 'veil.scopeFull' },
  ];

  const veilLabel = $derived.by(() => {
    if (!drafting.veilActive) return t('veil.label');
    if (settings.veilScope === 'full') return t('veil.scopeFull');
    if (settings.veilScope === 'paragraph') return `${t('veil.label')} · ${t('veil.scopeParagraphShort')}`;
    return `${t('veil.label')} · ${t('veil.scopeLineShort')}`;
  });

  function onWindowKeydown(e: KeyboardEvent): void {
    if (!ui.focus || !drafting.veilActive || ui.modalOpen()) return;
    const bareAltLeft =
      e.code === 'AltLeft' &&
      e.key === 'Alt' &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.shiftKey &&
      !e.isComposing &&
      !e.getModifierState('AltGraph');
    if (bareAltLeft) {
      e.preventDefault();
      if (!e.repeat) drafting.armAltPeek();
      return;
    }
    drafting.stopPeek();
  }

  function onWindowKeyup(e: KeyboardEvent): void {
    if (e.code === 'AltLeft' || e.key === 'Alt') {
      if (ui.focus && drafting.veilActive) e.preventDefault();
      drafting.stopPeek();
    }
  }

  function onWindowPointerdown(e: PointerEvent): void {
    if (!ui.veilPopoverOpen) return;
    if (e.target instanceof Node && wrapEl?.contains(e.target)) return;
    ui.veilPopoverOpen = false;
  }

  function onVisibility(): void {
    if (document.visibilityState !== 'visible') drafting.stopPeek();
  }

  function toggleVeilPopover(): void {
    ui.sprintPopoverOpen = false;
    ui.lensPopoverOpen = false;
    ui.veilPopoverOpen = !ui.veilPopoverOpen;
  }

  function toggleLensPopover(): void {
    ui.veilPopoverOpen = false;
    ui.sprintPopoverOpen = false;
    ui.lensPopoverOpen = !ui.lensPopoverOpen;
  }

  const lensLabel = $derived.by(() => {
    if (craftLenses.active === 'dialogue') {
      return craftLenses.dialogueInvert ? t('lenses.narrationOnly') : t('lenses.dialogue');
    }
    if (craftLenses.active === 'repeats') return t('lenses.repeats');
    if (craftLenses.active === 'words') return t('lenses.words');
    return t('lenses.title');
  });

  onDestroy(() => {
    drafting.stopPeek();
  });
</script>

<svelte:window
  onkeydown={onWindowKeydown}
  onkeyup={onWindowKeyup}
  onblur={() => drafting.stopPeek()}
  onpointerdown={onWindowPointerdown}
  onpointerup={() => drafting.stopPeek()}
  onpointercancel={() => drafting.stopPeek()}
  onvisibilitychange={onVisibility}
/>

<div
  class="fcomfort"
  class:reserve-win={reserveWindowControls}
  bind:this={wrapEl}
  data-testid="focus-comfort-bar"
>
  {#if drafting.veilActive}
    <button
      type="button"
      class="fpill peek"
      class:on={drafting.veilPeeking}
      data-testid="focus-veil-peek"
      aria-pressed={drafting.veilPeeking}
      onpointerdown={(e) => {
        e.preventDefault();
        try {
          e.currentTarget.setPointerCapture?.(e.pointerId);
        } catch {}
        drafting.startImmediatePeek();
      }}
      onpointerup={() => drafting.stopPeek()}
      onpointercancel={() => drafting.stopPeek()}
      onlostpointercapture={() => drafting.stopPeek()}
      onkeydown={(e) => {
        if (e.key === ' ' || e.key === 'Enter') {
          e.preventDefault();
          e.stopPropagation();
          drafting.startImmediatePeek();
        }
      }}
      onkeyup={(e) => {
        if (e.key === ' ' || e.key === 'Enter') {
          e.stopPropagation();
          drafting.stopPeek();
        }
      }}
      onblur={() => drafting.stopPeek()}
    >
      <Icon name="eye" size={13} />
      <span>{t('veil.holdToPeek')}</span>
    </button>
  {/if}

  <button
    type="button"
    class="fpill"
    class:active={drafting.veilActive}
    data-testid="focus-veil-btn"
    aria-haspopup="dialog"
    aria-expanded={ui.veilPopoverOpen}
    onclick={toggleVeilPopover}
  >
    <Icon name={drafting.veilActive ? 'eyeOff' : 'eye'} size={13} />
    <span>{veilLabel}</span>
  </button>

  {#if craftLenses.activeDocIsProse}
    <button
      type="button"
      class="fpill"
      class:active={craftLenses.active !== null}
      data-testid="focus-lens-btn"
      aria-haspopup="dialog"
      aria-expanded={ui.lensPopoverOpen}
      onclick={toggleLensPopover}
    >
      <Icon name="eye" size={13} />
      <span>{lensLabel}</span>
    </button>
  {/if}

  {#if readAloud.availableOnPlatform && craftLenses.activeDocIsProse && !chapterFlow.open}
    <button
      type="button"
      class="fpill"
      class:active={readAloud.visible}
      data-testid="focus-read-aloud-btn"
      onclick={() => {
        if (readAloud.visible) readAloud.togglePlayPause();
        else void readAloud.startFromEditor(false);
      }}
    >
      <Icon name="volume" size={13} />
      <span>{t('readAloud.action')}</span>
    </button>
  {/if}

  <button
    type="button"
    class="fpill"
    class:active={sprint.status !== 'idle'}
    data-testid="focus-sprint-btn"
    aria-haspopup="dialog"
    aria-expanded={ui.sprintPopoverOpen}
    onclick={() => {
      ui.lensPopoverOpen = false;
      sprint.togglePopover('focus');
    }}
  >
    <Icon name="timer" size={13} />
    <span>{sprint.pillText}</span>
  </button>

  {#if ui.veilPopoverOpen}
    <div class="vpop" role="dialog" aria-label={t('veil.popoverTitle')} data-testid="focus-veil-popover">
      <div class="vrow">
        <span class="vhead">{t('veil.popoverTitle')}</span>
        <button
          type="button"
          role="switch"
          class="vswitch"
          class:on={drafting.veilActive}
          aria-checked={drafting.veilActive}
          aria-label={t('veil.toggleLabel')}
          data-testid="veil-toggle"
          onclick={() => drafting.setVeil(!drafting.veilActive)}
        ><span class="vknob" aria-hidden="true"></span></button>
      </div>

      <div class="vseg" role="radiogroup" aria-label={t('veil.scopeGroup')}>
        {#each SCOPES as item (item.id)}
          <button
            type="button"
            role="radio"
            class="vseg-btn"
            class:on={settings.veilScope === item.id}
            aria-checked={settings.veilScope === item.id}
            data-testid="veil-scope-{item.id}"
            onclick={() => {
              drafting.setVeilScope(item.id);
              if (!drafting.veilActive) drafting.setVeil(true);
            }}
          >{t(item.labelKey)}</button>
        {/each}
      </div>

      <p class="vnote">{t('veil.hint')}</p>

      <div class="vdiv" aria-hidden="true"></div>

      <div class="vrow">
        <div class="vcopy">
          <span class="vlabel">{t('settings.typewriterScroll')}</span>
          <span class="vsub">{t('settings.typewriterScrollHint')}</span>
        </div>
        <button
          type="button"
          role="switch"
          class="vswitch"
          class:on={settings.typewriterScroll}
          aria-checked={settings.typewriterScroll}
          aria-label={t('settings.typewriterScroll')}
          data-testid="focus-typewriter-toggle"
          onclick={() => settings.set('typewriterScroll', !settings.typewriterScroll)}
        ><span class="vknob" aria-hidden="true"></span></button>
      </div>
    </div>
  {/if}
</div>

<style>
  .fcomfort {
    position: absolute;
    top: 14px;
    right: 22px;
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    animation: fade-in 0.45s var(--ease);
  }
  .fcomfort.reserve-win {
    right: 160px;
  }
  .fpill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: var(--radius-btn);
    border: 1px solid transparent;
    background: transparent;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: var(--ink-3);
    cursor: pointer;
    transition:
      color 0.15s var(--ease),
      background-color 0.15s var(--ease),
      border-color 0.15s var(--ease);
  }
  .fpill:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .fpill.active {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: color-mix(in oklch, var(--akari) 10%, transparent);
  }
  .fpill.peek {
    color: var(--ink-2);
    border-color: var(--line);
    background: var(--bg-drawer);
    touch-action: none;
  }
  .fpill.peek.on {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .fpill:focus-visible,
  .vswitch:focus-visible,
  .vseg-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .vpop {
    position: absolute;
    top: calc(100% + 8px);
    right: 0;
    width: 288px;
    padding: 14px;
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    border: 1px solid var(--line);
    box-shadow: 0 14px 30px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .vrow {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .vhead {
    font-size: 11px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .vcopy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .vlabel {
    font-size: 13px;
    color: var(--ink);
  }
  .vsub,
  .vnote {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--ink-3);
  }
  .vdiv {
    height: 1px;
    background: var(--line-soft);
  }
  .vseg {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 3px;
    padding: 3px;
    border-radius: var(--radius-btn);
    background: var(--bg);
    border: 1px solid var(--line-soft);
  }
  .vseg-btn {
    padding: 6px 4px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    font-size: 12px;
    color: var(--ink-3);
    cursor: pointer;
  }
  .vseg-btn:hover {
    color: var(--ink-2);
  }
  .vseg-btn.on {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: color-mix(in oklch, var(--akari) 11%, transparent);
  }
  .vswitch {
    position: relative;
    flex-shrink: 0;
    width: 34px;
    height: 20px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: var(--bg);
    cursor: pointer;
    padding: 0;
  }
  .vswitch.on {
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    background: color-mix(in oklch, var(--akari) 22%, var(--bg));
  }
  .vknob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--ink-3);
    transition: transform 0.15s var(--ease), background-color 0.15s var(--ease);
  }
  .vswitch.on .vknob {
    transform: translateX(14px);
    background: var(--akari);
  }
  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .fcomfort,
    .fpill,
    .vknob {
      animation: none;
      transition: none;
    }
  }
</style>
