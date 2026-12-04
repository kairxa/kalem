<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { binder } from '../../stores/binder.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Select from '../../components/ui/Select.svelte';
  import { portal, sheetKeys, viewModal } from '../../components/ui/sheet';
  import { failureText, formatApprox, formatInt, formatUsd, modelValue, parseModelValue, providerName, sendText } from '../format';
  import { ta } from '../i18n';
  import { aiIpc, type AiMemoryBuilt, type AiMemoryEstimate, type AiMemoryScope, type AiModelRef } from '../ipc';
  import { aiStore } from '../store.svelte';
  import ConsentSheet from './ConsentSheet.svelte';

  let { onclose }: { onclose: () => void } = $props();

  type ResultState = 'done' | 'partial' | 'stopped' | 'cancelled';

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let startButton = $state<HTMLButtonElement | null>(null);

  let model = $state<AiModelRef | null>(untrack(() => aiStore.model));
  const status = untrack(() => aiStore.memory);
  let scope = $state<AiMemoryScope>(status && status.built + status.stale > 0 ? 'stale' : 'all');
  let estimate = $state.raw<AiMemoryEstimate | null>(null);
  let asking = $state(false);

  untrack(() => {
    if (!aiStore.build || aiStore.build.quiet) aiStore.result = null;
  });

  const build = $derived(aiStore.build && !aiStore.build.quiet ? aiStore.build : null);
  const refreshing = $derived(!!aiStore.build?.quiet);
  const result = $derived<AiMemoryBuilt | null>(aiStore.result);
  const phase = $derived(build ? 'running' : result ? 'result' : 'estimate');
  const options = $derived(aiStore.modelOptions(model));

  $effect(() => {
    const m = model;
    const s = scope;
    void aiStore.memory;
    if (phase !== 'estimate' || !m) return;
    let live = true;
    void aiIpc
      .aiMemoryEstimate(m, s)
      .then((e) => {
        if (live) estimate = e;
      })
      .catch((e) => {
        if (live) ui.report(e);
      });
    return () => {
      live = false;
    };
  });

  const shown = $derived(estimate && model && estimate.model.provider === model.provider && estimate.model.model === model.model && estimate.scope === scope ? estimate : null);

  onMount(() => sheet?.focus());
  let placed = false;
  $effect(() => {
    if (placed || !shown) return;
    placed = true;
    void tick().then(() => {
      if (document.activeElement !== sheet) return;
      (startButton && !startButton.disabled ? startButton : sheet?.querySelector<HTMLElement>('input:checked'))?.focus();
    });
  });

  const costKind = $derived.by((): 'usd' | 'plan' | 'local' | null => {
    if (!shown || !model) return null;
    if (model.provider === 'custom') return null;
    if (!shown.cloud) return 'local';
    if (model.provider === 'chatgpt') return 'plan';
    return shown.cost_usd !== null ? 'usd' : null;
  });

  function costText(kind: 'usd' | 'plan' | 'local', usd: number | null): string {
    if (kind === 'local') return ta('ai.sheet.costLocal');
    if (kind === 'plan') return ta('ai.sheet.costPlan');
    const cost = formatUsd(usd ?? 0);
    return cost === null ? ta('ai.sheet.costTiny') : ta('ai.sheet.costUsd', { cost });
  }

  function chooseModel(value: string) {
    const ref = parseModelValue(value);
    if (ref) model = ref;
  }

  function start() {
    if (!model || !shown || shown.scenes === 0 || aiStore.build || asking) return;
    if (shown.consent_needed) asking = true;
    else void run();
  }

  async function run() {
    const m = model;
    if (!m || aiStore.build) return;
    asking = false;
    const job = aiStore.buildMemory(m, scope);
    await tick();
    sheet?.querySelector<HTMLElement>('[data-testid="ai-memory-stop"]')?.focus();
    try {
      await job;
    } catch (e) {
      ui.report(e);
    }
    await tick();
    if (sheet?.isConnected) sheet.querySelector<HTMLElement>('[data-testid="ai-memory-close"]')?.focus();
  }

  async function notNow() {
    asking = false;
    await tick();
    startButton?.focus();
  }

  const resultState = $derived.by((): ResultState | null => {
    if (!result) return null;
    if (result.cancelled) return 'cancelled';
    if (result.stopped) return 'stopped';
    return result.failed.length ? 'partial' : 'done';
  });

  const title = (id: string) => binder.find(id)?.node.title || ta('ai.sheet.untitled');

  const total = $derived(build?.total || shown?.scenes || 0);
  const done = $derived(build?.done ?? 0);
  const stepLabel = $derived.by(() => {
    if (!build || !build.total) return ta('ai.sheet.starting');
    if (build.id === null) return build.done >= build.total ? ta('ai.sheet.finishing') : ta('ai.sheet.starting');
    return ta('ai.sheet.step', { n: formatInt(Math.min(build.done + 1, build.total)), total: formatInt(build.total) });
  });
</script>

<div class="layer" {@attach portal} inert={!!(asking && model && shown)}>
  <div class="scrim" role="presentation" onclick={onclose}></div>
  <div
    class="sheet"
    role="dialog"
    data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    tabindex="-1"
    data-testid="ai-memory-sheet"
    data-phase={phase}
    bind:this={sheet}
    {@attach viewModal}
    onkeydown={(e) => sheetKeys(e, sheet, onclose)}
  >
    <h2 id="{uid}-title">{ta('ai.sheet.title')}</h2>

    {#if phase === 'estimate'}
      <div class="field" data-testid="ai-memory-model">
        <span class="small" id="{uid}-model">{ta('ai.sheet.model')}</span>
        <div onpointerdowncapture={() => void aiStore.loadModels()} onfocusin={() => void aiStore.loadModels()}>
          <Select testid="ai-memory-model-select" labelledby="{uid}-model" value={model ? modelValue(model) : ''} {options} onchange={chooseModel} />
        </div>
        {#if !model}<p class="note">{ta('ai.sheet.noModel')}</p>{/if}
      </div>

      <fieldset>
        <legend>{ta('ai.sheet.scope')}</legend>
        {#each [['stale', 'ai.sheet.scopeStale'], ['all', 'ai.sheet.scopeAll']] as const as [value, label] (value)}
          <label class="choice">
            <input type="radio" name="{uid}-scope" data-testid="ai-memory-scope" {value} checked={scope === value} onchange={() => (scope = value)} />
            {ta(label)}
          </label>
        {/each}
      </fieldset>

      <div class="estimate" data-testid="ai-memory-estimate" aria-live="polite" aria-busy={!shown && !!model}>
        {#if shown && model}
          <p class="lead" data-testid="ai-memory-estimate-scenes">
            {shown.scenes === 1 ? ta('ai.sheet.scenesOne') : ta('ai.sheet.scenes', { n: formatInt(shown.scenes) })}{#if shown.fresh}<span class="dim">{` · ${ta('ai.sheet.fresh', { n: formatInt(shown.fresh) })}`}</span>{/if}
          </p>
          <p data-testid="ai-memory-estimate-tokens" data-in={shown.input_tokens} data-out={shown.output_tokens}>
            {ta('ai.sheet.tokens', { in: formatApprox(shown.input_tokens), out: formatApprox(shown.output_tokens) })}
          </p>
          {#if costKind}
            <p data-testid="ai-memory-estimate-cost" data-kind={costKind}>{costText(costKind, shown.cost_usd)}</p>
          {/if}
          <p class="dim" data-testid="ai-memory-fits" data-fits={shown.fits}>
            {shown.fits ? ta('ai.sheet.fits', { book: formatInt(shown.book_tokens), context: formatInt(shown.context) }) : ta('ai.sheet.tooBig')}
          </p>
          {#if shown.sends.length}
            <h3 class="label-caps" id="{uid}-sends">{ta(shown.cloud ? 'ai.sheet.sends' : 'ai.sheet.sendsLocal', { provider: providerName(model.provider) })}</h3>
            <ul class="sends" data-testid="ai-memory-sends" aria-labelledby="{uid}-sends">
              {#each shown.sends as send (send)}
                <li data-testid="ai-memory-send" data-send={send}>{sendText(send)}</li>
              {/each}
            </ul>
          {/if}
          {#if shown.scenes === 0}
            <p class="note">{ta('ai.sheet.nothing')}</p>
          {/if}
          {#if refreshing}
            <p class="note" role="status" data-testid="ai-memory-refreshing">{ta('ai.memory.refreshing')}</p>
          {/if}
        {:else if model}
          <p class="dim">{ta('ai.sheet.estimating')}</p>
        {/if}
      </div>
    {:else if phase === 'running'}
      <div class="running">
        <div
          class="progress"
          role="progressbar"
          aria-label={ta('ai.sheet.progress')}
          aria-valuemin={0}
          aria-valuemax={total}
          aria-valuenow={done}
          aria-valuetext={stepLabel}
          data-testid="ai-memory-progress"
        >
          <span class="bar"><i style:transform="scaleX({total ? Math.min(done / total, 1) : 0})"></i></span>
        </div>
        <p class="step" aria-live="polite" data-testid="ai-memory-progress-label">{stepLabel}</p>
      </div>
    {:else if result && resultState}
      <div class="result" role="status" data-testid="ai-memory-result" data-state={resultState}>
        {#if resultState === 'cancelled'}
          <p class="lead">{ta('ai.sheet.cancelled', { n: formatInt(result.built) })}</p>
        {:else if resultState === 'stopped' && result.stopped}
          <p class="lead bad">{failureText(result.stopped)}</p>
          <p class="dim">{ta('ai.sheet.stopped', { n: formatInt(result.built) })}</p>
        {:else}
          <p class="lead">{result.built === 1 ? ta('ai.sheet.doneOne') : ta('ai.sheet.done', { n: formatInt(result.built) })}</p>
        {/if}
        <p class="dim" data-testid="ai-memory-result-status">
          {ta('ai.memory.status', { built: formatInt(result.status.built), scenes: formatInt(result.status.scenes) })}
        </p>
        {#if result.failed.length}
          <p class="dim">{ta('ai.sheet.partial')}</p>
          <ul class="failed">
            {#each result.failed as f (f.id)}
              <li data-testid="ai-memory-failed" data-id={f.id} data-failure={f.failure}>
                <span class="scene">{title(f.id)}</span>
                <span class="why">{failureText(f.failure)}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}

    <footer class="foot sheet-actions">
      <button type="button" class="btn-cancel" data-testid="ai-memory-close" onclick={onclose}>{ta('ai.sheet.close')}</button>
      {#if phase === 'estimate'}
        <button
          type="button"
          class="btn-action"
          data-testid="ai-memory-start"
          disabled={!model || !shown || shown.scenes === 0 || refreshing}
          bind:this={startButton}
          onclick={start}>{ta('ai.sheet.start')}</button
        >
      {:else if phase === 'running'}
        <button type="button" class="btn-action" data-testid="ai-memory-stop" onclick={() => void aiStore.cancelBuild()}>{ta('ai.sheet.stop')}</button>
      {/if}
    </footer>
  </div>
</div>

{#if asking && model && shown}
  <ConsentSheet provider={model.provider} sends={shown.sends} onallow={() => void run()} oncancel={() => void notNow()} />
{/if}

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 42;
    animation: fade 0.2s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(380px, 100vw);
    display: flex;
    flex-direction: column;
    overflow-y: auto;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    padding: 16px 22px 0;
    z-index: 43;
    color: var(--ink);
    animation: slide 0.24s var(--ease);
    scrollbar-width: thin;
  }
  h2 {
    margin: 0 0 16px;
    padding: 4px 0 14px;
    border-bottom: 1px solid var(--line-soft);
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    letter-spacing: -0.005em;
    color: var(--ink);
  }
  h3 {
    margin: 16px 0 6px;
    font-weight: 400;
  }
  .small,
  legend {
    display: block;
    padding: 0;
    margin: 0 0 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .field {
    margin: 0 0 14px;
  }
  fieldset {
    border: 0;
    margin: 0 0 14px;
    padding: 0;
    min-width: 0;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 3px 0;
    color: var(--ink);
    cursor: pointer;
  }
  .choice input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--akari);
    cursor: inherit;
  }
  .estimate,
  .result,
  .running {
    padding-top: 14px;
    font-size: 13px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .estimate {
    border-top: 1px solid var(--line-soft);
  }
  .result,
  .running {
    padding-top: 0;
  }
  .estimate p,
  .result p {
    margin: 0 0 6px;
  }
  .lead {
    font-family: var(--serif);
    font-size: 17px;
    line-height: 1.4;
    color: var(--ink);
  }
  .lead.bad {
    color: var(--shu);
  }
  .dim {
    color: var(--ink-3);
  }
  .note {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--ink-2);
  }
  .sends,
  .failed {
    margin: 0;
    padding: 0 0 0 18px;
    line-height: 1.6;
  }
  .sends li::marker,
  .failed li::marker {
    color: var(--ink-3);
  }
  .failed li {
    padding: 2px 0;
  }
  .failed .scene {
    color: var(--ink);
  }
  .failed .why {
    display: block;
    font-size: 12px;
    color: var(--ink-3);
  }
  .progress {
    padding: 6px 0;
  }
  .bar {
    display: block;
    height: 2px;
    background: var(--line-soft);
    border-radius: 1px;
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--akari);
    transform-origin: left center;
    transition: transform 0.24s var(--ease);
  }
  .step {
    margin: 8px 0 0;
    color: var(--ink-2);
  }
  .foot {
    position: sticky;
    bottom: 0;
    margin-top: auto;
    padding: 16px 0 20px;
    background: var(--bg-drawer);
  }
  @keyframes slide {
    from {
      transform: translateX(20px);
      opacity: 0;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sheet,
    .scrim {
      animation: none;
    }
    .bar i {
      transition: none;
    }
  }
</style>
