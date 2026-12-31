<script lang="ts">
  import { onDestroy } from 'svelte';
  import Icon from '../components/ui/Icon.svelte';
  import type { VeilScope } from '../editor/extensions/veil';
  import { intlTag, t } from '../i18n';
  import { chapterFlow } from '../stores/chapterFlow.svelte';
  import { craftLenses } from '../stores/craftLenses.svelte';
  import { drafting } from '../stores/drafting.svelte';
  import { editorSession, SAVE_HINT } from '../stores/editorSession.svelte';
  import { sceneFind } from '../stores/sceneFind.svelte';
  import { settings } from '../stores/settings.svelte';
  import { sprint } from '../stores/sprint.svelte';
  import { formatCount, formatNumber, stats } from '../stores/stats.svelte';
  import { ui } from '../stores/ui.svelte';
  import { mobile } from './hooks.svelte';
  import { SAVE_LABEL } from './spineFormat';

  let { onexit }: { onexit: () => void } = $props();

  const active = $derived(editorSession.active);
  const sprintActive = $derived(sprint.status !== 'idle');
  const progressPct = $derived(
    sprintActive ? Math.round(sprint.progress * 100) : Math.min(100, Math.round((stats.sessionProgress ?? 0) * 100)),
  );
  const sessLabel = $derived(sprintActive ? sprint.pillText : stats.mobileSessionText);
  const compactSess = $derived.by(() => {
    void intlTag();
    if (stats.sessionTarget) return `${formatNumber(stats.sessionCount)} / ${formatNumber(stats.sessionTarget)}`;
    return formatCount(stats.sessionCount, stats.unit);
  });
  const displaySessLabel = $derived(
    sprintActive ? sprint.pillText : mobile.viewportWidth <= 440 ? compactSess : stats.mobileSessionText,
  );

  const SCOPES: readonly { id: VeilScope; labelKey: 'veil.scopeLine' | 'veil.scopeParagraph' | 'veil.scopeFull' }[] = [
    { id: 'line', labelKey: 'veil.scopeLine' },
    { id: 'paragraph', labelKey: 'veil.scopeParagraph' },
    { id: 'full', labelKey: 'veil.scopeFull' },
  ];

  onDestroy(() => {
    drafting.stopPeek();
  });
</script>

<svelte:window
  onpointerup={() => drafting.stopPeek()}
  onpointercancel={() => drafting.stopPeek()}
  onblur={() => drafting.stopPeek()}
/>

{#if ui.veilPopoverOpen}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="m-vbackdrop" onclick={() => (ui.veilPopoverOpen = false)}></div>
  <div class="m-vsheet" role="dialog" aria-label={t('veil.popoverTitle')} data-testid="focus-veil-popover">
    <div class="m-vtop">
      <span class="m-vhead">{t('veil.popoverTitle')}</span>
      <button
        type="button"
        class="m-vclose"
        aria-label={t('sprint.close')}
        data-testid="mobile-veil-close"
        onclick={() => (ui.veilPopoverOpen = false)}
      >
        <Icon name="close" size={16} />
      </button>
    </div>

    <div class="m-vrow">
      <span class="m-vlabel">{t('veil.toggleLabel')}</span>
      <button
        type="button"
        role="switch"
        class="m-vswitch"
        class:on={drafting.veilActive}
        aria-checked={drafting.veilActive}
        aria-label={t('veil.toggleLabel')}
        data-testid="veil-toggle"
        onclick={() => drafting.setVeil(!drafting.veilActive)}
      ><span class="m-vknob" aria-hidden="true"></span></button>
    </div>

    <div class="m-vseg" role="radiogroup" aria-label={t('veil.scopeGroup')}>
      {#each SCOPES as item (item.id)}
        <button
          type="button"
          role="radio"
          class="m-vseg-btn"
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

    <p class="m-vnote">{t('veil.mobileHint')}</p>

    <div class="m-vrow m-vrow-stack">
      <div class="m-vcopy">
        <span class="m-vlabel">{t('settings.typewriterScroll')}</span>
        <span class="m-vhint">{t('settings.typewriterScrollHint')}</span>
      </div>
      <button
        type="button"
        role="switch"
        class="m-vswitch"
        class:on={settings.typewriterScroll}
        aria-checked={settings.typewriterScroll}
        aria-label={t('settings.typewriterScroll')}
        data-testid="focus-typewriter-toggle"
        onclick={() => settings.set('typewriterScroll', !settings.typewriterScroll)}
      ><span class="m-vknob" aria-hidden="true"></span></button>
    </div>
  </div>
{/if}

<div class="m-fbar" data-testid="mobile-focus-bar">
  <div class="m-fleft">
    <button
      type="button"
      class="m-fexit"
      data-testid="focus-exit"
      aria-label={t('mobile.focusExit')}
      onclick={onexit}
    >
      <Icon name="focus" size={16} />
      <span class="m-flbl">{t('mobile.focusExit')}</span>
    </button>

    <button
      type="button"
      class="m-fctrl"
      class:on={drafting.veilActive}
      data-testid="mobile-focus-veil"
      aria-label={t('veil.label')}
      aria-haspopup="dialog"
      aria-expanded={ui.veilPopoverOpen}
      onclick={() => {
        ui.sprintPopoverOpen = false;
        ui.lensPopoverOpen = false;
        ui.veilPopoverOpen = !ui.veilPopoverOpen;
      }}
    >
      <Icon name="eyeOff" size={16} />
      <span class="m-flbl">{t('veil.label')}</span>
    </button>

    {#if editorSession.activeId && !ui.comicFullMode && !chapterFlow.open}
      <button
        type="button"
        class="m-fctrl"
        class:on={sceneFind.open}
        data-testid="mobile-focus-find"
        aria-label={t('sceneFind.label')}
        aria-expanded={sceneFind.open}
        onclick={() => {
          ui.veilPopoverOpen = false;
          ui.sprintPopoverOpen = false;
          ui.lensPopoverOpen = false;
          if (sceneFind.open) sceneFind.close(true);
          else sceneFind.openFromSelection(false);
        }}
      >
        <Icon name="search" size={16} />
      </button>
    {/if}

    {#if drafting.veilActive}
      <button
        type="button"
        class="m-fctrl m-fpeek"
        class:on={drafting.veilPeeking}
        data-testid="mobile-veil-peek"
        aria-label={t('veil.holdToPeek')}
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
            drafting.startImmediatePeek();
          }
        }}
        onkeyup={(e) => {
          if (e.key === ' ' || e.key === 'Enter') drafting.stopPeek();
        }}
        onblur={() => drafting.stopPeek()}
      >
        <Icon name="eye" size={16} />
        <span class="m-flbl m-flbl-peek">{t('veil.peekShort')}</span>
      </button>
    {/if}
    {#if craftLenses.activeDocIsProse && !chapterFlow.open}
      <button
        type="button"
        class="m-fctrl"
        class:on={craftLenses.active !== null || ui.lensPopoverOpen}
        data-testid="mobile-focus-lens"
        aria-label={t('lenses.title')}
        aria-haspopup="dialog"
        aria-expanded={ui.lensPopoverOpen}
        onclick={() => {
          ui.veilPopoverOpen = false;
          ui.sprintPopoverOpen = false;
          ui.lensPopoverOpen = !ui.lensPopoverOpen;
        }}
      >
        <Icon name="lens" size={16} />
        <span class="m-flbl">{t('lenses.title')}</span>
      </button>
    {/if}
  </div>

  <div class="m-fprog">
    {#if active}
      {#if active.save === 'unsaved' && !active.orphan}
        {@const hint = `${t(SAVE_LABEL.unsaved)} — ${t(SAVE_HINT[active.error ?? 'locked'])} ${t('save.retry')}`}
        <button
          type="button"
          class="m-fsave m-save-retry"
          data-state="unsaved"
          data-testid="save-state"
          data-error={active.error ?? undefined}
          title={hint}
          aria-label={hint}
          onclick={() => void editorSession.flushAll()}
        >
          <i></i><span>{t(SAVE_LABEL.unsaved)}</span>
        </button>
      {:else}
        <span
          class="m-fsave"
          data-state={active.save}
          data-testid="save-state"
          data-error={active.error ?? undefined}
          title={active.save === 'unsaved' ? t(SAVE_HINT[active.error ?? 'locked']) : undefined}
        >
          <i></i><span>{t(SAVE_LABEL[active.save])}</span>
        </span>
      {/if}
    {/if}
    <button
      type="button"
      class="m-fsprint"
      data-testid="mobile-focus-sprint"
      aria-haspopup="dialog"
      title={t('sprint.meterTooltip')}
      aria-label={`${settings.showTargets || sprintActive ? sessLabel : t('sprint.label')} — ${t('sprint.meterTooltip')}`}
      onclick={() => sprint.togglePopover('mobile')}
    >
      {#if settings.showTargets || sprintActive}
        <span class="m-fmeter" aria-hidden="true"><span style:width="{progressPct}%"></span></span>
        <span class="m-fsess">{displaySessLabel}</span>
      {:else}
        <span class="m-fsess">{t('sprint.label')}</span>
      {/if}
    </button>
  </div>
</div>

<style>
  .m-fbar {
    position: fixed;
    left: 0;
    right: 0;
    bottom: var(--kb, 0px);
    z-index: 26;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px calc(12px + var(--safe-right, 0px)) calc(10px + var(--safe-bottom-eff, 0px)) calc(12px + var(--safe-left, 0px));
    background: var(--bg);
    max-width: 100vw;
    box-sizing: border-box;
  }
  .m-fleft {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex-shrink: 0;
  }
  .m-fexit,
  .m-fctrl {
    min-width: 44px;
    min-height: 44px;
    padding: 0 12px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: color-mix(in oklch, var(--bg) 82%, transparent);
    color: var(--ink-2);
    font-size: 13px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    white-space: nowrap;
  }
  .m-fctrl.on {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: color-mix(in oklch, var(--akari) 10%, transparent);
  }
  .m-fpeek {
    touch-action: none;
  }
  @media (max-width: 390px) {
    .m-fbar {
      gap: 6px;
      padding-left: calc(8px + var(--safe-left, 0px));
      padding-right: calc(8px + var(--safe-right, 0px));
    }
    .m-fleft {
      gap: 4px;
    }
  }
  @media (max-width: 599px) {
    .m-fexit,
    .m-fctrl {
      padding: 0 10px;
    }
    .m-flbl {
      display: none;
    }
  }
  .m-fprog {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
    min-width: 0;
    flex: 1 1 auto;
  }
  .m-fsave {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    max-width: 100%;
    height: 18px;
    line-height: 18px;
    font-size: 12px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .m-fsave span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-save-retry {
    position: relative;
    min-height: 0;
    cursor: pointer;
    text-decoration: underline dotted color-mix(in oklch, var(--shu) 60%, transparent) 1px;
    text-underline-offset: 2px;
  }
  .m-save-retry::after {
    content: '';
    position: absolute;
    inset: -13px -8px;
  }
  .m-save-retry:focus-visible,
  .m-fexit:focus-visible,
  .m-fctrl:focus-visible,
  .m-fsprint:focus-visible,
  .m-vswitch:focus-visible,
  .m-vseg-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .m-fsave i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    display: none;
  }
  .m-fsave[data-state='dirty'] i {
    display: inline-block;
    background: var(--ink-3);
  }
  .m-fsave[data-state='saving'] i {
    display: inline-block;
    background: var(--akari);
  }
  .m-fsave[data-state='unsaved'] {
    color: var(--shu);
  }
  .m-fsave[data-state='unsaved'] i {
    display: inline-block;
    background: var(--shu);
  }
  .m-fsprint {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    justify-content: center;
    gap: 3px;
    min-height: 44px;
    border: 0;
    background: transparent;
    padding: 2px 0;
    margin: 0;
    max-width: 100%;
    cursor: pointer;
    border-radius: var(--radius-sm);
  }
  .m-fmeter {
    display: block;
    width: clamp(44px, 18vw, 120px);
    height: 1px;
    border-radius: 2px;
    background: color-mix(in oklch, var(--ink-3) 40%, transparent);
    overflow: visible;
  }
  .m-fmeter span {
    display: block;
    height: 2px;
    margin-top: -0.5px;
    border-radius: 2px;
    background: var(--akari);
  }
  .m-fsess {
    display: block;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .m-vbackdrop {
    position: fixed;
    inset: 0;
    z-index: 34;
    background: color-mix(in oklch, var(--shadow) 45%, transparent);
  }
  .m-vsheet {
    position: fixed;
    left: 0;
    right: 0;
    bottom: var(--kb, 0px);
    z-index: 35;
    padding: 18px calc(18px + var(--safe-right, 0px)) calc(18px + var(--safe-bottom-eff, 0px)) calc(18px + var(--safe-left, 0px));
    border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
    background: var(--bg-raise);
    border-top: 1px solid var(--line);
    box-shadow: 0 -14px 30px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .m-vtop {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .m-vclose {
    width: 44px;
    height: 44px;
    margin: -8px -10px -8px 0;
    border-radius: var(--radius-btn);
    display: grid;
    place-items: center;
    color: var(--ink-2);
  }
  .m-vrow {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .m-vrow-stack {
    padding-top: 10px;
    border-top: 1px solid var(--line-soft);
  }
  .m-vcopy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .m-vhint {
    font-size: 12px;
    line-height: 1.4;
    color: var(--ink-3);
  }
  .m-vhead {
    font-size: 11px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .m-vlabel {
    font-size: 14px;
    color: var(--ink);
  }
  .m-vnote {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ink-3);
  }
  .m-vseg {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4px;
    padding: 4px;
    border-radius: var(--radius-lg);
    background: var(--bg);
    border: 1px solid var(--line-soft);
  }
  .m-vseg-btn {
    min-height: 44px;
    padding: 6px 4px;
    border-radius: var(--radius-btn);
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-3);
    font-size: 13px;
  }
  .m-vseg-btn.on {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: color-mix(in oklch, var(--akari) 11%, transparent);
  }
  .m-vswitch {
    position: relative;
    flex-shrink: 0;
    width: 44px;
    height: 26px;
    min-height: 26px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: var(--bg);
    padding: 0;
  }
  .m-vswitch::after {
    content: '';
    position: absolute;
    inset: -9px 0;
  }
  .m-vswitch.on {
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    background: color-mix(in oklch, var(--akari) 22%, var(--bg));
  }
  .m-vknob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--ink-3);
    transition: transform 0.15s var(--ease), background-color 0.15s var(--ease);
  }
  .m-vswitch.on .m-vknob {
    transform: translateX(18px);
    background: var(--akari);
  }
</style>
