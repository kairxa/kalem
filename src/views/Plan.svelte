<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { TransitionConfig } from 'svelte/transition';
  import { ease, reducedMotion, viewFade } from '../lib/actions/motion';
  import StepBook from '../lib/components/plan/StepBook.svelte';
  import StepCharacters from '../lib/components/plan/StepCharacters.svelte';
  import StepCharts from '../lib/components/plan/StepCharts.svelte';
  import StepPage from '../lib/components/plan/StepPage.svelte';
  import StepScenes from '../lib/components/plan/StepScenes.svelte';
  import GuideSheet from '../lib/components/plot/GuideSheet.svelte';
  import PlanSwitch from '../lib/components/plot/PlanSwitch.svelte';
  import { hasPendingSwitchFocus } from '../lib/components/ui/RoomSwitch.svelte';
  import PlotTip from '../lib/components/plot/PlotTip.svelte';
  import Icon from '../lib/components/ui/Icon.svelte';
  import { isImeKey } from '../lib/editor/ime';
  import { t, type MessageKey } from '../lib/i18n';
  import { firstOpenStep, planProgress, type StepProgress } from '../lib/plan/progress';
  import type { StepNo } from '../lib/plan/steps';
  import { binder } from '../lib/stores/binder.svelte';
  import { codex } from '../lib/stores/codex.svelte';
  import { plot } from '../lib/stores/plot.svelte';
  import { project } from '../lib/stores/project.svelte';
  import { formatNumber } from '../lib/stores/stats.svelte';
  import { ui } from '../lib/stores/ui.svelte';

  const STEP_MS = 180;

  const uid = $props.id();
  const progress = $derived(planProgress(binder.tree, project.info, codex.entries));
  let step = $state<StepNo>(untrack(() => firstOpenStep(planProgress(binder.tree, project.info, codex.entries))));
  let announce = $state('');
  let main = $state<HTMLElement>();
  let rail = $state<HTMLElement>();

  const name = (n: StepNo) => t(`plan.step.${n}` as MessageKey);
  const hint = (n: StepNo) => t(`plan.hint.${n}` as MessageKey);
  const STATE: Record<StepProgress['state'], MessageKey> = { empty: 'plan.state.empty', partial: 'plan.state.partial', done: 'plan.state.done' };

  function countText(p: StepProgress): string {
    if (p.step <= 2 || !p.total) return '';
    if (p.step === 6) return t(p.total === 1 ? 'plan.scenes1' : 'plan.scenes', { n: formatNumber(p.total) });
    return t('plan.count', { done: formatNumber(p.done), total: formatNumber(p.total) });
  }

  function panelIn(node: Element): TransitionConfig {
    if (reducedMotion() || typeof (node as HTMLElement).animate !== 'function') return { duration: 0 };
    return { duration: STEP_MS, easing: ease, css: (k) => `opacity: ${0.15 + 0.85 * k}; transform: translateY(${((1 - k) * 4).toFixed(2)}px)` };
  }

  function rest(el: HTMLElement) {
    el.dataset.rest = 'true';
    const wake = () => {
      delete el.dataset.rest;
      for (const ev of ['keydown', 'input', 'pointerdown', 'blur']) el.removeEventListener(ev, wake);
    };
    for (const ev of ['keydown', 'input', 'pointerdown', 'blur']) el.addEventListener(ev, wake);
  }

  async function focusPanel() {
    await tick();
    const panel = main?.querySelector<HTMLElement>('[data-testid="plan-panel"]');
    const first =
      panel?.querySelector<HTMLElement>('[data-plan-field]') ??
      panel?.querySelector<HTMLElement>('[data-plan-add]') ??
      panel?.querySelector<HTMLElement>('.body button') ??
      panel?.querySelector<HTMLElement>('[data-testid="plan-next"]');
    if (first?.hasAttribute('data-plan-field')) rest(first);
    first?.focus({ preventScroll: true });
    main?.querySelector('.scroller')?.scrollTo?.({ top: 0 });
  }

  async function go(n: StepNo) {
    if (n === step) return void focusPanel();
    step = n;
    announce = t('plan.announce', { n, name: name(n) });
    await focusPanel();
  }

  function toGrid() {
    ui.plotSub = 'plot';
    ui.view = 'plot';
    ui.plotShowSeq++;
  }

  function onRailKey(e: KeyboardEvent) {
    const keys: Record<string, number> = { ArrowDown: 1, ArrowUp: -1, ArrowRight: 1, ArrowLeft: -1 };
    const buttons = [...(rail?.querySelectorAll<HTMLElement>('[data-testid="plan-step"]') ?? [])];
    const i = buttons.indexOf(e.target as HTMLElement);
    if (i < 0) return;
    let to: number | null = null;
    if (e.key in keys) to = Math.max(0, Math.min(buttons.length - 1, i + keys[e.key]));
    else if (e.key === 'Home') to = 0;
    else if (e.key === 'End') to = buttons.length - 1;
    if (to === null) return;
    e.preventDefault();
    buttons[to].focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (isImeKey(e) || e.defaultPrevented || ui.view !== 'plan' || ui.modalOpen() || plot.guide) return;
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const el = e.target as HTMLElement | null;
    if (el?.closest?.('input, textarea, select, [contenteditable="true"], [role="combobox"], [role="listbox"], [role="menu"], [role="dialog"]')) return;
    if (e.key === 'p' || e.key === 'P') {
      e.preventDefault();
      toGrid();
    } else if (e.key === '?') {
      e.preventDefault();
      plot.guide = true;
    }
  }

  onMount(() => {
    announce = t('plan.announce', { n: step, name: name(step) });
    if (!hasPendingSwitchFocus()) void focusPanel();
    return () => {
      plot.guide = false;
    };
  });
</script>

<svelte:window {onkeydown} />

<section class="plan glow" data-testid="plan-view" data-page="plan" data-step={step} aria-label={t('plan.title')} bind:this={main} in:viewFade|global out:viewFade|global>
  <div class="scroller">
    <div class="sheet">
      <header class="top room-head">
        <div class="kicker room-kicker">
          <span>{t('binder.manuscript')}</span>
          <span class="dot" aria-hidden="true"></span>
          <span>{t('view.plot')}</span>
        </div>
        <div class="rooms">
          <PlanSwitch room="plan" onswitch={toGrid} />
          <button class="help" data-testid="plan-guide-open" aria-label={t('plot.guide.open')} aria-expanded={plot.guide} data-tip={t('plot.guide.tip')} onclick={() => (plot.guide = !plot.guide)}>?</button>
        </div>
      </header>

      <div class="row">
        <nav class="rail" aria-label={t('plan.rail')} data-testid="plan-rail" bind:this={rail}>
          <ol>
            {#each progress as p (p.step)}
              <li>
                <button
                  class="st"
                  data-testid="plan-step"
                  data-step={p.step}
                  data-state={p.state}
                  data-done={p.done}
                  data-total={p.total}
                  aria-current={p.step === step ? 'step' : undefined}
                  tabindex={p.step === step ? 0 : -1}
                  onclick={() => void go(p.step)}
                  onkeydown={onRailKey}
                >
                  <span class="num" aria-hidden="true">{p.step}</span>
                  <span class="sname" data-testid="plan-step-name">{name(p.step)}</span>
                  <i class="state {p.state}" aria-hidden="true"></i>
                  <span class="visually-hidden">{t(STATE[p.state])}</span>
                  <span class="count" data-testid="plan-step-count">{countText(p)}</span>
                </button>
              </li>
            {/each}
          </ol>
        </nav>

        {#key step}
          <div class="panel" data-testid="plan-panel" data-plan-panel data-step={step} role="region" aria-labelledby="{uid}-title" in:panelIn>
            <div class="of" aria-hidden="true">{step} / 7</div>
            <h1 id="{uid}-title" data-testid="plan-panel-title">{name(step)}</h1>
            <p class="hint" data-testid="plan-panel-hint">{hint(step)}</p>
            <div class="body">
              {#if step === 1}
                <StepBook which="logline" labelledby="{uid}-title" />
              {:else if step === 2}
                <StepBook which="synopsis" labelledby="{uid}-title" />
              {:else if step === 3}
                <StepCharacters />
              {:else if step === 4}
                <StepPage />
              {:else if step === 5}
                <StepCharts ongo={(n) => void go(n)} />
              {:else if step === 6}
                <StepScenes mode="list" ongo={(n) => void go(n)} />
              {:else}
                <StepScenes mode="notes" ongo={(n) => void go(n)} />
              {/if}
            </div>
            <footer class="nav">
              <button class="back" data-testid="plan-back" aria-disabled={step === 1 ? 'true' : undefined} onclick={() => step > 1 && void go((step - 1) as StepNo)}>
                <Icon name="chev" size={11} class="left" />{t('plan.back')}
              </button>
              {#if step < 7}
                <span class="ahead">
                  <span class="to" aria-hidden="true">{name((step + 1) as StepNo)}</span>
                  <button class="next" data-testid="plan-next" onclick={() => void go((step + 1) as StepNo)}>
                    {t('plan.next')}<Icon name="chev" size={11} />
                  </button>
                </span>
              {:else}
                <button class="next" data-testid="plan-next" onclick={toGrid}>{t('plan.close')}<Icon name="chev" size={11} /></button>
              {/if}
            </footer>
          </div>
        {/key}
      </div>
    </div>
  </div>
  <div class="visually-hidden" aria-live="polite" data-testid="plan-announce">{announce}</div>
  <PlotTip root={main} />
</section>
{#if plot.guide}
  <GuideSheet onclose={() => (plot.guide = false)} />
{/if}

<style>
  .plan {
    position: absolute;
    inset: 0;
    isolation: isolate;
    --glow-at: ellipse 620px 760px at calc(50% + 60px) 40%;
    --glow-tint: var(--glow);
  }
  .scroller {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .sheet {
    padding: var(--room-top) 0 96px;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-wrap: wrap;
    gap: 4px 20px;
    min-height: 22px;
    margin-bottom: 30px;
  }
  .row {
    max-width: calc(var(--text-w) + 248px + var(--room-x) + var(--room-x-end));
    padding: 0 var(--room-x-end) 0 var(--room-x);
    display: grid;
    grid-template-columns: 200px 48px minmax(0, var(--text-w));
  }
  .kicker .dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  .rooms {
    display: inline-flex;
    align-items: center;
    gap: 12px;
  }
  .help {
    position: relative;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    display: inline-grid;
    place-items: center;
    border: 1px solid var(--line);
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    color: var(--ink-3);
    transition:
      border-color 0.15s var(--ease),
      color 0.15s var(--ease);
  }
  .help:hover,
  .help[aria-expanded='true'] {
    border-color: var(--akari);
    color: var(--akari);
  }
  .help:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .help {
    width: 32px;
    height: 32px;
    min-width: 0;
    min-height: 0;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .help::after {
    content: '';
    position: absolute;
    inset: -7px;
  }

  .rail {
    grid-column: 1;
    align-self: start;
    position: sticky;
    top: 24px;
  }
  .rail ol {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .st {
    position: relative;
    width: 100%;
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr) 8px;
    grid-template-rows: auto auto;
    column-gap: 8px;
    align-items: center;
    padding: 5px 7px;
    border: 1px solid transparent;
    border-radius: var(--radius-card);
    text-align: left;
    color: var(--ink-3);
    transition:
      color 0.2s,
      border-color 0.2s,
      background-color 0.2s;
  }
  .st:hover {
    color: var(--ink-2);
    background: var(--bg-raise);
  }
  .st[aria-current='step'] {
    color: var(--ink);
    background: color-mix(in oklch, var(--akari) 7%, var(--bg-raise));
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .num {
    font-family: var(--serif);
    font-style: italic;
    font-size: 15px;
    font-variant-numeric: tabular-nums;
  }
  .sname {
    font-size: 14px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .state {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .state.partial {
    box-shadow: inset 0 0 0 1px var(--koke);
    background: linear-gradient(90deg, var(--koke) 50%, transparent 50%);
  }
  .state.done {
    box-shadow: none;
    background: var(--koke);
  }
  .count {
    grid-column: 2;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .count:empty {
    display: none;
  }

  .panel {
    grid-column: 3;
    min-width: 0;
  }
  .of {
    font-size: 12px;
    letter-spacing: 0.09em;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  h1 {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 34px;
    line-height: 1.12;
    letter-spacing: -0.012em;
    margin: 8px 0 8px;
    color: var(--ink);
    font-variation-settings: 'opsz' 60;
  }
  .hint {
    margin: 0 0 28px;
    max-width: 58ch;
    font-size: 15px;
    line-height: 1.5;
    color: var(--ink-3);
    text-wrap: pretty;
  }
  .nav {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 40px;
    padding-top: 14px;
    border-top: 3px double var(--line);
  }
  .back,
  .next {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 0 3px;
    font-size: 13.5px;
    transition:
      color 0.2s,
      border-color 0.2s,
      background-color 0.2s;
  }
  .back {
    color: var(--ink-3);
  }
  .back :global(.left) {
    transform: rotate(180deg);
  }
  .back:hover:not([aria-disabled='true']) {
    color: var(--ink);
  }
  .back[aria-disabled='true'] {
    visibility: hidden;
  }
  .next {
    color: var(--akari);
    border-bottom: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
  }
  .next:hover {
    color: var(--ink);
    border-bottom-color: var(--ink);
  }
  .ahead {
    display: inline-flex;
    align-items: center;
    gap: 12px;
  }
  .to {
    font-size: 13px;
    color: var(--ink-3);
  }
  .st:focus-visible,
  .back:focus-visible,
  .next:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  @media (max-width: 900px) {
    .row {
      grid-template-columns: minmax(0, 1fr);
    }
    .rail {
      position: static;
      grid-column: 1;
      margin-bottom: 24px;
    }
    .rail ol {
      flex-direction: row;
      overflow-x: auto;
    }
    .st {
      width: auto;
    }
    .panel {
      grid-column: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .st,
    .back,
    .next {
      transition: none;
    }
  }
</style>
