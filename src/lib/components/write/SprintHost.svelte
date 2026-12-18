<script lang="ts">
  import { t } from '../../i18n';
  import { mobile } from '../../mobile/hooks.svelte';
  import { isMobileOs, os } from '../../platform';
  import { project } from '../../stores/project.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { SPRINT_MAX_MINUTES, SPRINT_MIN_MINUTES, SPRINT_PRESETS, sprint } from '../../stores/sprint.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';

  let { inert = false }: { inert?: boolean } = $props();

  let selectedMin = $state<number>(15);
  let customMode = $state(false);
  let customRaw = $state('20');
  let enterFocus = $state(false);
  let veilDuringSprint = $state(false);
  let popEl = $state<HTMLElement>();

  const reserveWindowControls = os !== 'mac' && !isMobileOs();
  const compact = $derived(mobile.isCompact);
  const showFloatingPill = $derived(
    !!project.info &&
      sprint.status !== 'idle' &&
      !ui.focus &&
      (!settings.showTargets || ui.view !== 'write'),
  );
  const showReachedBanner = $derived(
    !!project.info && sprint.status === 'reached' && !sprint.overflow,
  );

  $effect(() => {
    if (!ui.sprintPopoverOpen) return;
    enterFocus = ui.focus;
    veilDuringSprint = false;
  });

  function parsedMinutes(): number | null {
    const val = customMode ? Number(customRaw) : selectedMin;
    if (!Number.isInteger(val) || val < SPRINT_MIN_MINUTES || val > SPRINT_MAX_MINUTES) return null;
    return val;
  }

  async function onStart(): Promise<void> {
    const min = parsedMinutes();
    if (min === null || sprint.starting) return;
    await sprint.start({
      durationMin: min,
      enterFocus: ui.focus || enterFocus || veilDuringSprint,
      veilDuringSprint,
    });
  }

  function onWindowPointerdown(e: PointerEvent): void {
    if (!ui.sprintPopoverOpen || compact) return;
    const target = e.target;
    if (target instanceof Node && popEl?.contains(target)) return;
    if (
      target instanceof Element &&
      target.closest(
        '[data-testid="focus-sprint-btn"], [data-testid="target-meter-sprint-btn"], [data-testid="sprint-floating-pill"], [data-testid="mobile-focus-sprint"], [data-testid="mobile-session-count"]',
      )
    ) {
      return;
    }
    ui.sprintPopoverOpen = false;
  }
</script>

<svelte:window onpointerdown={onWindowPointerdown} />

<div class="sprint-host" {inert} data-testid="sprint-host">
  <span class="visually-hidden" role="status" aria-live="polite" data-testid="sprint-live">
    {sprint.announcement}
  </span>

  {#if showFloatingPill}
    <button
      type="button"
      class="float-pill"
      class:compact
      data-testid="sprint-floating-pill"
      onclick={() => sprint.togglePopover('center')}
    >
      <Icon name="timer" size={13} />
      <span>{sprint.pillText}</span>
    </button>
  {/if}

  {#if showReachedBanner}
    <div
      class="reached"
      class:compact
      data-testid="sprint-reached-banner"
    >
      <span class="reached-msg">
        <span class="dot" aria-hidden="true"></span>
        <b>{t('sprint.reachedHeading', { min: sprint.durationMin })}</b>
        <span class="sep" aria-hidden="true">·</span>
        <span>{sprint.reachedDeltaLabel || sprint.deltaLabel}</span>
      </span>
      <span class="reached-actions">
        <button type="button" class="sbtn ghost" data-testid="sprint-keep-going" onclick={() => sprint.keepGoing()}>
          {t('sprint.keepGoing')}
        </button>
        <button type="button" class="sbtn primary" data-testid="sprint-finish" onclick={() => void sprint.finish()}>
          {t('sprint.finish')}
        </button>
      </span>
    </div>
  {/if}

  {#if ui.sprintPopoverOpen && project.info}
    {#if compact}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="sbackdrop" onclick={() => (ui.sprintPopoverOpen = false)}></div>
    {/if}
    <div
      class="spop"
      class:compact
      class:anchor-focus={!compact && ui.sprintAnchor === 'focus'}
      class:anchor-meter={!compact && ui.sprintAnchor === 'meter'}
      class:anchor-center={!compact && (ui.sprintAnchor === 'center' || ui.sprintAnchor === 'mobile')}
      class:reserve-win={reserveWindowControls}
      role="dialog"
      aria-label={t('sprint.title')}
      data-testid="sprint-popover"
      bind:this={popEl}
    >
      <div class="shead">
        <span class="stitle">{t('sprint.title')}</span>
        <span class="shint">{t('sprint.whereHint')}</span>
      </div>

      {#if sprint.status !== 'idle'}
        <p class="srunning" data-testid="sprint-popover-status">
          {sprint.status === 'running'
            ? t('sprint.focusRunning', { left: sprint.remainingLabel, delta: sprint.deltaLabel })
            : t('sprint.focusReached', { min: sprint.durationMin, delta: sprint.deltaLabel })}
        </p>
        <div class="sactions">
          <button type="button" class="sbtn ghost" data-testid="sprint-cancel-btn" onclick={() => sprint.cancel()}>
            {t('sprint.cancelSprint')}
          </button>
          <button type="button" class="sbtn primary" data-testid="sprint-finish-btn" onclick={() => void sprint.finish()}>
            {t('sprint.finish')}
          </button>
        </div>
      {:else}
        <div class="schips" role="radiogroup" aria-label={t('sprint.duration')}>
          {#each SPRINT_PRESETS as mins (mins)}
            <button
              type="button"
              role="radio"
              class="schip"
              class:on={!customMode && selectedMin === mins}
              aria-checked={!customMode && selectedMin === mins}
              data-testid="sprint-preset-{mins}"
              onclick={() => {
                customMode = false;
                selectedMin = mins;
              }}
            >{t('sprint.minutesShort', { min: mins })}</button>
          {/each}
          <button
            type="button"
            role="radio"
            class="schip"
            class:on={customMode}
            aria-checked={customMode}
            data-testid="sprint-preset-custom"
            onclick={() => (customMode = true)}
          >{t('sprint.custom')}</button>
        </div>

        {#if customMode}
          <label class="scustom">
            <span>{t('sprint.customMinutes')}</span>
            <input
              type="number"
              min={SPRINT_MIN_MINUTES}
              max={SPRINT_MAX_MINUTES}
              step="1"
              data-testid="sprint-custom-input"
              bind:value={customRaw}
            />
          </label>
        {/if}

        {#if !ui.focus}
          <label class="scheck">
            <input type="checkbox" data-testid="sprint-enter-focus" bind:checked={enterFocus} />
            <span>{t('sprint.enterFocus')}</span>
          </label>
        {/if}
        <label class="scheck">
          <input type="checkbox" data-testid="sprint-veil-check" bind:checked={veilDuringSprint} />
          <span>{t('sprint.veilDuringSprint')}</span>
        </label>

        <div class="sactions">
          <button type="button" class="sbtn ghost" onclick={() => (ui.sprintPopoverOpen = false)}>
            {t('sprint.close')}
          </button>
          <button
            type="button"
            class="sbtn primary"
            data-testid="sprint-start-btn"
            disabled={parsedMinutes() === null || sprint.starting}
            onclick={() => void onStart()}
          >
            {t('sprint.start', { min: parsedMinutes() ?? selectedMin })}
          </button>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .sprint-host {
    position: fixed;
    inset: 0;
    pointer-events: none;
    z-index: 44;
  }
  .float-pill {
    pointer-events: auto;
    position: fixed;
    right: 22px;
    bottom: 18px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: var(--radius-pill);
    background: var(--bg-raise);
    border: 1px solid color-mix(in oklch, var(--akari) 50%, transparent);
    color: var(--ink);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    box-shadow: 0 14px 30px -18px var(--shadow);
    cursor: pointer;
  }
  .float-pill.compact {
    right: calc(14px + var(--safe-right, 0px));
    bottom: calc(var(--mobile-spine-h) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 12px);
    min-height: 44px;
  }
  .reached {
    pointer-events: auto;
    position: fixed;
    left: 50%;
    bottom: 64px;
    transform: translateX(-50%);
    max-width: min(640px, calc(100vw - 32px));
    padding: 10px 14px;
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    border: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
    box-shadow: 0 14px 30px -18px var(--shadow);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .reached.compact {
    bottom: calc(var(--mobile-spine-h) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 12px);
    flex-wrap: wrap;
    width: calc(100vw - 24px);
  }
  .reached-msg {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-variant-numeric: tabular-nums;
  }
  .reached-msg b {
    font-weight: 500;
    color: var(--ink);
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--akari);
  }
  .sep {
    color: var(--ink-3);
  }
  .reached-actions {
    display: inline-flex;
    gap: 8px;
    flex-shrink: 0;
  }
  .sbackdrop {
    pointer-events: auto;
    position: fixed;
    inset: 0;
    background: color-mix(in oklch, var(--shadow) 45%, transparent);
  }
  .spop {
    pointer-events: auto;
    position: fixed;
    width: 276px;
    padding: 14px;
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    border: 1px solid var(--line);
    box-shadow: 0 14px 30px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .spop.anchor-focus {
    top: 52px;
    right: 22px;
  }
  .spop.anchor-focus.reserve-win {
    right: 160px;
  }
  .spop.anchor-meter {
    right: 24px;
    bottom: 72px;
  }
  .spop.anchor-center {
    top: 64px;
    right: 24px;
  }
  .spop.compact {
    left: 0;
    right: 0;
    bottom: var(--kb, 0px);
    width: auto;
    border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
    border-bottom: 0;
    padding: 18px calc(18px + var(--safe-right, 0px)) calc(18px + var(--safe-bottom-eff, 0px)) calc(18px + var(--safe-left, 0px));
  }
  .shead {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .stitle {
    font-size: 11px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .shint {
    font-size: 11px;
    color: var(--ink-3);
  }
  .srunning {
    margin: 0;
    font-size: 13px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .schips {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 5px;
  }
  .schip {
    padding: 7px 4px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 12px;
    cursor: pointer;
  }
  .spop.compact .schip {
    min-height: 44px;
  }
  .schip.on {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: color-mix(in oklch, var(--akari) 11%, transparent);
  }
  .scustom {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12.5px;
    color: var(--ink-2);
  }
  .scustom input {
    width: 84px;
    padding: 5px 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .scheck {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .scheck input {
    accent-color: var(--akari);
    width: 15px;
    height: 15px;
  }
  .spop.compact .scheck {
    min-height: 40px;
  }
  .sactions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .sbtn {
    padding: 6px 12px;
    border-radius: var(--radius-btn);
    font-size: 12.5px;
    white-space: nowrap;
    cursor: pointer;
  }
  .spop.compact .sbtn,
  .reached.compact .sbtn {
    min-height: 44px;
    padding: 6px 14px;
  }
  .sbtn.ghost {
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
  }
  .sbtn.ghost:hover {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .sbtn.primary {
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    background: transparent;
    color: var(--akari);
  }
  .sbtn.primary:hover:not(:disabled),
  .sbtn.primary:focus-visible {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .sbtn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .sbtn:focus-visible,
  .schip:focus-visible,
  .float-pill:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
