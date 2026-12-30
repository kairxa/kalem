<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { deskDock } from '../../stores/deskDock.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { binder } from '../../stores/binder.svelte';
  import { failureText, formatApprox, formatInt, formatUsd, providerName } from '../format';
  import { ta, type AiMessageKey } from '../i18n';
  import type { AiSend, AiTaskEstimate } from '../ipc';
  import { aiStore } from '../store.svelte';
  import { aiTasks, THINKS, type Scope } from '../tasks.svelte';
  import { editorView } from '../../editor/codemirror';
  import { settings } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { aiDockedRoom } from '../../stores/media.svelte';
  import AiHome from './AiHome.svelte';
  import { shouldFold } from '../layout';
  import AskAnswer from './AskAnswer.svelte';
  import CodexList from './CodexList.svelte';
  import ConsentSheet from './ConsentSheet.svelte';
  import MemorySheet from './MemorySheet.svelte';
  import SynopsisList from './SynopsisList.svelte';
  import Icon from '../../components/ui/Icon.svelte';
  import type { BinderNode } from '../../ipc';

  const uid = $props.id();
  let panel = $state<HTMLElement | null>(null);
  let goButton = $state<HTMLButtonElement | null>(null);

  const t = $derived(aiTasks.task);
  const phase = $derived(aiTasks.phase);
  const model = $derived(aiStore.model);
  const e = $derived<AiTaskEstimate | null>(aiTasks.estimate);
  const blocked = $derived(aiTasks.blocked);
  const reason = $derived(aiTasks.reason);
  const home = $derived(aiTasks.home);
  const titleKey = $derived(home ? 'ai.home.title' : (`ai.task.${t}` as AiMessageKey));
  const takesThink = $derived(THINKS.includes(t));
  const readsKey = $derived(t === 'unmark' || t === 'codex' ? null : (`ai.reads.${t}` as AiMessageKey));
  const hasPrompt = $derived(t === 'edit' || t === 'feedback');
  const showEstimate = $derived(!home && phase === 'estimate' && t !== 'unmark' && (t !== 'codex' || aiTasks.asking));

  $effect(() => {
    void aiTasks.opened;
    if (!aiTasks.open) return;
    untrack(() => {
      void tick().then(() => {
        if (aiTasks.home) {
          const p = aiTasks.picked;
          const at = p ? `ai-home-${p}` : 'ai-home-feedback';
          panel?.querySelector<HTMLElement>(`[data-testid="${at}"]`)?.focus();
          return;
        }
        const box = panel?.querySelector<HTMLElement>('[data-testid="ai-ask-input"], [data-testid="ai-panel-prompt"]');
        (box ?? (aiTasks.task === 'unmark' ? goButton : panel))?.focus();
      });
    });
  });
  $effect(() => {
    if (!e || !goButton || goButton.disabled) return;
    untrack(() => {
      if (document.activeElement === panel) goButton!.focus();
    });
  });

  function close(): void {
    aiTasks.close();
    const tile = document.querySelector<HTMLElement>('[data-testid="ai-tile"]');
    if (editorSession.activeId || !tile) editorSession.focus();
    else tile.focus();
  }

  function back(): void {
    aiTasks.back();
  }

  function toFeedback(): void {
    void aiTasks.pick('feedback', editorView());
  }

  function keys(node: HTMLElement): () => void {
    const onkeydown = (ev: KeyboardEvent) => {
      if (ev.isComposing || ev.keyCode === 229) return;
      if (ev.key === 'Escape' && !ev.defaultPrevented) {
        ev.preventDefault();
        ev.stopPropagation();
        close();
      }
    };
    node.addEventListener('keydown', onkeydown);
    return () => node.removeEventListener('keydown', onkeydown);
  }

  function boxKey(ev: KeyboardEvent): void {
    if (ev.isComposing || ev.keyCode === 229) return;
    if (ev.key === 'Enter' && !ev.shiftKey) {
      ev.preventDefault();
      void aiTasks.go();
    }
  }

  async function notNow(): Promise<void> {
    aiTasks.notNow();
    await tick();
    goButton?.focus();
  }

  const costKind = $derived.by((): 'usd' | 'plan' | 'local' | null => {
    if (!e || !model) return null;
    if (model.provider === 'custom') return null;
    if (!e.cloud) return 'local';
    if (model.provider === 'chatgpt') return 'plan';
    return e.cost_usd !== null ? 'usd' : null;
  });

  function costText(kind: 'usd' | 'plan' | 'local', usd: number | null): string {
    if (kind === 'local') return ta('ai.sheet.costLocal');
    if (kind === 'plan') return ta('ai.sheet.costPlan');
    const cost = formatUsd(usd ?? 0);
    return cost === null ? ta('ai.sheet.costTiny') : ta('ai.sheet.costUsd', { cost });
  }

  function rowText(send: AiSend, est: AiTaskEstimate): string {
    const words = formatInt(est.words);
    switch (send) {
      case 'scene_text':
        if (t === 'ask') return ta('ai.row.book', { words });
        if (aiTasks.scope === 'selection') return ta('ai.row.selection', { words });
        if (est.requests > 1 || aiTasks.scope === 'chapter' || aiTasks.scope === 'part') return ta('ai.row.scenes', { n: formatInt(est.requests), words });
        return ta('ai.row.scene', { words });
      case 'scene_titles':
        return ta('ai.row.titles');
      case 'synopses':
        return ta('ai.row.synopses');
      case 'codex_entries':
        return est.entries === 1 ? ta('ai.row.entriesOne') : ta('ai.row.entries', { n: formatInt(est.entries) });
      case 'lore_entries':
        return est.lore === 1 ? ta('ai.row.loreOne') : ta('ai.row.lore', { n: formatInt(est.lore) });
    }
  }

  const typedRow = $derived.by((): string | null => {
    if (!aiTasks.prompt.trim()) return null;
    if (t === 'ask') return ta('ai.row.question');
    if (t === 'feedback') return ta('ai.row.focus');
    if (t === 'edit') return ta('ai.row.instruction');
    return null;
  });

  const docsIn = (n: BinderNode): number => n.children.reduce((sum, c) => sum + (c.kind === 'doc' ? 1 : docsIn(c)), 0);

  const elapsed = $derived(Math.max(0, Math.floor((aiTasks.now - aiTasks.startedAt) / 1000)));
  const runText = $derived.by(() => {
    const p = aiTasks.progress;
    if (t === 'ask') return ta('ai.run.scenes', { n: formatInt(binder.tree ? docsIn(binder.tree.manuscript) : 0) });
    if (t === 'unmark') return ta('ai.run.placing');
    if (p && p.total > 1) {
      const n = Math.min(p.done + 1, p.total);
      return ta('ai.run.step', { n: formatInt(n), total: formatInt(p.total), title: aiTasks.title(p.id) });
    }
    if ((e?.requests ?? 1) > 1) return ta('ai.run.scenes', { n: formatInt(e!.requests) });
    return ta('ai.run.scene', { title: aiTasks.title(aiTasks.doc) });
  });
  const batch = $derived((e?.requests ?? 1) > 1);

  const answer = $derived(aiTasks.answer);
  const placedCount = $derived(aiTasks.rows.filter((r) => r.outcome === 'placed').length);
  function unmarkResultText(n: number): string {
    return n === 0 ? ta('ai.result.removedNone') : n === 1 ? ta('ai.result.removedOne') : ta('ai.result.removed', { n: formatInt(n) });
  }

  function placedResultText(task: typeof t, count: number): string {
    if (task === 'edit') return count === 1 ? ta('ai.result.editsOne') : ta('ai.result.edits', { n: formatInt(count) });
    if (task === 'feedback' || task === 'continuity') return count === 1 ? ta('ai.result.notesOne') : ta('ai.result.notes', { n: formatInt(count) });
    return '';
  }

  const resultText = $derived.by((): string => {
    const s = aiTasks.state;
    const a = answer;
    if (t === 'unmark') return unmarkResultText(aiTasks.removed ?? 0);
    if (s === 'cancelled' && (aiTasks.stopped || !a?.failure)) return ta('ai.result.cancelled');
    if (a?.failure && s !== 'done' && s !== 'empty' && s !== 'partial') return failureText(a.failure);
    if (s === 'empty') return ta('ai.result.empty');
    return placedResultText(t, placedCount);
  });
  const failedTitles = $derived((answer?.failed ?? []).map((f) => aiTasks.title(f.id)).join(', '));

  $effect(() => {
    if (!aiTasks.open || !aiDockedRoom.matches) return;
    const root = document.documentElement.style;
    root.setProperty('--aside-w', 'min(360px, 100vw)');
    return () => root.removeProperty('--aside-w');
  });

  $effect(() => {
    if (!aiTasks.open || aiDockedRoom.matches) return;
    ui.closeNarrowContents();
    const onWinKey = (ev: KeyboardEvent) => {
      if (ev.isComposing || ev.keyCode === 229) return;
      if (ev.key === 'Escape' && !ev.defaultPrevented && !ui.modalOpen()) {
        ev.preventDefault();
        ev.stopPropagation();
        close();
      }
    };
    window.addEventListener('keydown', onWinKey, true);
    return () => window.removeEventListener('keydown', onWinKey, true);
  });

  $effect(() => {
    return deskDock.registerPeer(
      'ai',
      () => {
        if (aiTasks.open) aiTasks.close();
      },
      undefined,
      () => aiTasks.open,
    );
  });

  $effect(() => {
    const isOpen = aiTasks.open;
    const docked = aiDockedRoom.matches;
    if (!isOpen) return;
    untrack(() => {
      const holdFold = docked && (settings.contentsOpen || deskDock.hasFoldedContents) && shouldFold(window.innerWidth);
      deskDock.claim('ai', { holdFold });
      if (holdFold) aiTasks.folded = true;
    });
    return () =>
      untrack(() => {
        if (!aiTasks.open) {
          deskDock.release('ai');
        } else {
          deskDock.releaseContentsFold('ai');
        }
        aiTasks.folded = false;
      });
  });
  $effect(() => {
    if (settings.contentsOpen) {
      untrack(() => {
        deskDock.userOpenedContents();
        aiTasks.folded = false;
      });
    }
  });

  let announce = $state('');
  $effect(() => {
    const text = phase === 'result' ? resultText || (aiTasks.state === 'done' || aiTasks.state === 'partial' ? ta('ai.result.ready') : '') : '';
    untrack(() => (announce = text));
  });

  const sendAgain = $derived(phase === 'result' && (aiTasks.state === 'failed' || aiTasks.state === 'stopped' || aiTasks.state === 'cancelled') && t !== 'unmark');
  const footAction = $derived.by((): 'go' | 'stop' | 'again' | null => {
    if (home) return null;
    if (phase === 'estimate' && (t !== 'codex' || aiTasks.asking)) return 'go';
    if (phase === 'running' && t !== 'unmark') return 'stop';
    return sendAgain ? 'again' : null;
  });
</script>

{#if aiTasks.open}
  {#if !aiDockedRoom.matches}
    <div class="scrim" role="presentation" data-testid="ai-panel-scrim" onclick={close}></div>
  {/if}
  <div
    class="panel"
    role="region"
    aria-labelledby="{uid}-title"
    data-chrome="sheet"
    data-testid="ai-panel"
    id="ai-panel-region"
    data-view={home ? 'home' : 'task'}
    data-task={home ? undefined : t}
    data-phase={home ? undefined : phase}
    data-scope={home ? undefined : aiTasks.scope}
    tabindex="-1"
    bind:this={panel}
    {@attach keys}
  >
    <header class="head">
      {#if !home && phase !== 'running'}
        <button type="button" class="back" data-testid="ai-panel-back" aria-label={ta('ai.panel.backLabel')} onclick={back}>
          <span class="chev" aria-hidden="true"><Icon name="chev" size={12} /></span>{ta('ai.panel.back')}
        </button>
      {/if}
      <h2 id="{uid}-title">{ta(titleKey)}</h2>
      <button type="button" class="x" data-testid="ai-panel-close" aria-label={ta('ai.panel.close')} title={ta('ai.panel.close')} onclick={close}>
        <Icon name="close" size={14} />
      </button>
    </header>

    {#if model && (home || (t !== 'unmark' && t !== 'codex'))}
      <p class="dim model" data-testid="ai-send-model">{ta('ai.panel.model', { model: model.model, provider: providerName(model.provider) })}</p>
    {/if}

    {#if home}
      <AiHome />
    {:else if phase === 'estimate'}
      {#if readsKey}
        <p class="dim reads" data-testid="ai-panel-reads">{ta(readsKey)}</p>
      {/if}
      {#if t === 'ask' && aiTasks.hasSelection}
        <p class="note nudge" data-testid="ai-ask-selection">
          {ta('ai.ask.selection')}
          <button type="button" class="link" data-testid="ai-ask-to-feedback" onclick={toFeedback}>{ta('ai.ask.toFeedback')}</button>
        </p>
      {/if}
      {#if aiTasks.scopes.length > 1}
        <fieldset data-testid="ai-panel-scope">
          <legend>{ta('ai.panel.scope')}</legend>
          {#each aiTasks.scopes as s (s)}
            <label class="choice">
              <input type="radio" name="{uid}-scope" value={s} data-scope={s} checked={aiTasks.scope === s} onchange={() => aiTasks.setScope(s as Scope)} />
              {ta(`ai.scope.${s}` as AiMessageKey)}
            </label>
          {/each}
        </fieldset>
      {/if}

      {#if t === 'ask'}
        <label class="field">
          <span class="small">{ta('ai.ask.label')}</span>
          <input
            type="text"
            class="text"
            data-testid="ai-ask-input"
            placeholder={ta('ai.ask.hint')}
            value={aiTasks.prompt}
            oninput={(ev) => aiTasks.setPrompt(ev.currentTarget.value)}
            onkeydown={boxKey}
            autocomplete="off"
            spellcheck="true"
          />
        </label>
      {:else if hasPrompt}
        <label class="field">
          <span class="small">{ta(t === 'edit' ? 'ai.prompt.edit' : 'ai.prompt.feedback')}</span>
          <input
            type="text"
            class="text"
            data-testid="ai-panel-prompt"
            placeholder={ta(t === 'edit' ? 'ai.prompt.editHint' : 'ai.prompt.feedbackHint')}
            value={aiTasks.prompt}
            oninput={(ev) => aiTasks.setPrompt(ev.currentTarget.value)}
            onkeydown={boxKey}
            autocomplete="off"
            spellcheck="true"
          />
        </label>
      {/if}

      {#if t === 'unmark'}
        <p class="lead small-lead">{ta('ai.panel.unmarkLead')}</p>
      {/if}

      {#if t === 'synopsis' && aiTasks.scope === 'scene' && aiTasks.memorySummary && e?.memory_fresh}
        <button type="button" class="quiet memory" data-testid="ai-synopsis-proposal-memory" onclick={() => aiTasks.fromMemory()}>{ta('ai.synopsis.memory')}</button>
      {/if}

      {#if showEstimate}
        <div class="estimate" class:refreshing={aiTasks.refreshing} data-testid="ai-send" aria-busy={aiTasks.refreshing || (!e && !(t === 'ask' && !aiTasks.prompt.trim()))}>
          {#if e && model}
            <h3 class="label-caps" id="{uid}-sends">{e.cloud ? ta('ai.panel.whatGoes') : ta('ai.panel.whatGoesLocal', { provider: providerName(model.provider) })}</h3>
            <ul class="sends" aria-labelledby="{uid}-sends">
              {#each e.sends as send (send)}
                <li data-testid="ai-send-row" data-send={send}>{rowText(send, e)}</li>
              {/each}
              {#if typedRow}<li data-testid="ai-send-typed">{typedRow}</li>{/if}
              {#if e.sends.includes('scene_text')}<li class="dim" data-testid="ai-send-comments">{ta('ai.row.comments')}</li>{/if}
            </ul>
            <p data-testid="ai-send-tokens" data-in={e.input_tokens} data-out={e.output_tokens}>
              {ta('ai.sheet.tokens', { in: formatApprox(e.input_tokens), out: formatApprox(e.output_tokens) })}{#if e.requests > 1}<span class="dim">{` · ${ta('ai.panel.requests', { n: formatInt(e.requests) })}`}</span>{/if}
            </p>
            {#if costKind}
              <p data-testid="ai-send-cost" data-kind={costKind}>{costText(costKind, e.cost_usd)}</p>
            {/if}
            {#if takesThink}
              <p class="dim" data-testid="ai-send-think" data-think={aiTasks.think}>{ta('ai.think.using', { level: ta(`ai.think.${aiTasks.think}` as AiMessageKey) })}</p>
            {/if}
            <p class={reason ? 'note bad' : 'dim'} id="{uid}-fits" data-testid="ai-send-fits" data-fits={!reason}>
              {reason ?? ta('ai.panel.fits', { tokens: formatInt(e.input_tokens + e.output_tokens), context: formatInt(e.context) })}
            </p>
            {#if e.memory_needed}
              <button type="button" class="quiet memory" data-testid="ai-memory-needed" onclick={() => aiTasks.openMemorySheet()}>{ta('ai.memory.needed')}</button>
            {/if}
          {:else if t === 'ask' && !aiTasks.prompt.trim()}
            <p class="dim" data-testid="ai-ask-first">{ta('ai.ask.first')}</p>
          {:else}
            <p class="dim">{ta('ai.panel.estimating')}</p>
          {/if}
        </div>
      {/if}
    {:else if phase === 'running'}
      <div class="running">
        <p class="lead">{runText}</p>
        <p class="dim" data-testid="ai-elapsed" data-seconds={elapsed}>{ta('ai.run.elapsed', { s: formatInt(elapsed) })}</p>
        {#if batch && t !== 'ask'}
          {@const p = aiTasks.progress}
          {@const total = p?.total || e?.requests || 0}
          {@const done = p?.done ?? 0}
          <div
            class="progress"
            role="progressbar"
            aria-label={ta('ai.sheet.progress')}
            aria-valuemin={0}
            aria-valuemax={total}
            aria-valuenow={done}
            data-testid="ai-progress"
            data-done={done}
            data-total={total}
          >
            <span class="bar"><i style:transform="scaleX({total ? Math.min(done / total, 1) : 0})"></i></span>
          </div>
        {/if}
      </div>
    {:else}
      <div class="result" data-testid="ai-result" data-state={aiTasks.state ?? undefined} data-failure={answer?.failure ?? undefined}>
        {#if resultText}<p class={aiTasks.state === 'failed' || aiTasks.state === 'stopped' ? 'lead bad' : 'lead'} data-testid="ai-result-text">{resultText}</p>{/if}
        {#if aiTasks.state === 'stopped' && answer?.failed.length === 0 && aiTasks.progress}
          <p class="dim">{ta('ai.result.stopped', { n: formatInt(aiTasks.progress.done), total: formatInt(aiTasks.progress.total) })}</p>
        {/if}
        {#if failedTitles}<p class="dim" data-testid="ai-result-failed">{ta('ai.result.failedScenes', { titles: failedTitles })}</p>{/if}
        {#if aiTasks.restore !== null}
          <p class="dim" data-testid="ai-result-restore" data-restore={aiTasks.restore}>{aiTasks.restore ? ta('ai.result.restore') : ta('ai.result.noRestore')}</p>
        {/if}
        {#if aiTasks.rows.length}
          <ul class="items">
            {#each aiTasks.rows as row, i (i)}
              <li data-testid="ai-result-item" data-outcome={row.outcome}>
                {#if row.outcome !== 'unreadable'}<span class="quote">{row.text}{#if row.replacement !== undefined}<span class="arrow" aria-hidden="true"> → </span><span class="visually-hidden">: </span>{row.replacement}{/if}</span>{/if}
                {#if row.outcome !== 'placed'}<span class="why">{row.outcome === 'unreadable' ? row.text : ta(`ai.outcome.${row.outcome}` as AiMessageKey)}</span>{/if}
              </li>
            {/each}
          </ul>
        {/if}
        {#if answer?.result?.kind === 'answer' && aiTasks.state !== 'cancelled'}
          <AskAnswer text={answer.result.text} cites={answer.result.cites} />
        {/if}
        {#if t === 'synopsis' && aiTasks.proposals.length}
          <SynopsisList />
        {/if}
        {#if t === 'codex'}
          <CodexList />
        {/if}
        {#if answer && aiTasks.state !== 'cancelled' && (answer.input_tokens || answer.output_tokens)}
          <p class="dim tokens">{ta('ai.result.tokens', { in: formatInt(answer.input_tokens), out: formatInt(answer.output_tokens) })}</p>
        {/if}
      </div>
    {/if}

    <p class="visually-hidden" aria-live="polite" data-testid="ai-announce">{announce}</p>

    {#if footAction}
      <footer class="foot sheet-actions">
        <button type="button" class="btn-cancel" onclick={close}>{ta('ai.panel.close')}</button>
        {#if footAction === 'go'}
          <button
            type="button"
            class="btn-action run"
            data-testid="ai-panel-go"
            disabled={blocked}
            aria-describedby={reason ? `${uid}-fits` : undefined}
            bind:this={goButton}
            onclick={() => void aiTasks.go()}>{ta(t === 'unmark' ? 'ai.panel.remove' : 'ai.panel.send')}</button
          >
        {:else if footAction === 'stop'}
          <button type="button" class="btn-action run" data-testid="ai-panel-stop" onclick={() => void aiTasks.stop()}>{ta('ai.panel.stop')}</button>
        {:else}
          <button type="button" class="btn-action run" data-testid="ai-panel-go" bind:this={goButton} onclick={() => void aiTasks.go()}>{ta('ai.panel.sendAgain')}</button>
        {/if}
      </footer>
    {/if}
  </div>
{/if}

{#if aiTasks.consent && model}
  <ConsentSheet provider={model.provider} sends={aiTasks.consent} onallow={() => aiTasks.allowed()} oncancel={() => void notNow()} />
{/if}

{#if aiTasks.memorySheet}
  <MemorySheet onclose={() => void aiTasks.memoryClosed()} />
{/if}

<style>
  .estimate.refreshing {
    opacity: 0.55;
    transition: opacity 0.15s ease 0.25s;
  }
  @media (prefers-reduced-motion: reduce) {
    .estimate.refreshing {
      transition: none;
    }
  }
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    z-index: 34;
    background: color-mix(in srgb, var(--bg) 45%, transparent);
  }
  .panel:focus {
    outline: none;
  }
  .panel {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(360px, 100vw);
    display: flex;
    flex-direction: column;
    overflow-y: auto;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    padding: 12px 22px 0;
    z-index: 35;
    color: var(--ink);
    animation: slide 0.24s var(--ease);
    scrollbar-width: thin;
  }
  .head {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin: 0 0 12px;
    padding: 4px 0 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    letter-spacing: -0.005em;
    color: var(--ink);
  }
  .x {
    width: 26px;
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-btn);
    color: var(--ink-3);
  }
  .x:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  h3 {
    margin: 0 0 6px;
    font-weight: 400;
  }
  .model {
    margin: 0 0 12px;
    font-size: 12px;
    overflow-wrap: anywhere;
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
    display: block;
    margin: 0 0 14px;
  }
  .text {
    width: 100%;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 14px;
  }
  .text:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  fieldset {
    border: 0;
    margin: 0 0 14px;
    padding: 0;
    min-width: 0;
  }
  .reads {
    margin: 4px 0 0;
    font-size: 12px;
    line-height: 1.45;
  }
  .reads {
    margin: 0 0 12px;
  }
  .nudge {
    margin: 0 0 12px;
    font-size: 12px;
    line-height: 1.45;
  }
  .nudge .link {
    display: inline;
    margin-left: 4px;
    padding: 0;
    font-size: 12px;
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 3px;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-right: 10px;
    padding: 3px 6px 3px 2px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .back:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .back .chev {
    display: inline-flex;
    transform: scaleX(-1);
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
    font-size: 13px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .estimate {
    padding-top: 14px;
    border-top: 1px solid var(--line-soft);
  }
  .estimate p,
  .result p,
  .running p {
    margin: 0 0 6px;
  }
  .lead {
    font-family: var(--serif);
    font-size: 17px;
    line-height: 1.4;
    color: var(--ink);
  }
  .small-lead {
    font-size: 15px;
    color: var(--ink-2);
  }
  .lead.bad,
  .note.bad {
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
  .items {
    margin: 0 0 10px;
    padding: 0 0 0 18px;
    line-height: 1.6;
  }
  .sends li::marker,
  .items li::marker {
    color: var(--ink-3);
  }
  .items li {
    padding: 2px 0;
  }
  .items .quote {
    display: block;
    font-family: var(--serif);
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .items .why {
    display: block;
    font-size: 12px;
    color: var(--ink-3);
  }
  .items .arrow {
    color: var(--ink-3);
  }
  .tokens {
    margin-top: 12px !important;
    font-size: 12px;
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
  .memory {
    display: block;
    margin: 0 0 12px;
    text-align: left;
  }
  .foot {
    position: sticky;
    bottom: 0;
    margin-top: auto;
    padding: 16px 0 20px;
    border-top: 1px solid var(--line-soft);
    background: var(--bg-drawer);
    justify-content: flex-end;
    gap: 8px;
  }
  .run:disabled {
    color: var(--ink-3);
    border-color: var(--line);
    cursor: default;
  }
  .quiet {
    padding: 6px 10px;
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
  }
  .quiet:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .quiet:focus-visible,
  .x:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  @keyframes slide {
    from {
      transform: translateX(20px);
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .panel {
      animation: none;
    }
    .bar i {
      transition: none;
    }
  }
</style>
