<script lang="ts">
  import { onMount } from 'svelte';
  import { portal, sheetKeys, viewModal } from '../../components/ui/sheet';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { providerName, sendText } from '../format';
  import { hostOf } from '../endpoint';
  import { ta } from '../i18n';
  import type { AiProviderId, AiSend } from '../ipc';
  import { aiStore } from '../store.svelte';

  let { provider, sends, onallow, oncancel }: { provider: AiProviderId; sends: AiSend[]; onallow: () => void; oncancel: () => void } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let cancelButton = $state<HTMLButtonElement | null>(null);
  let granting = $state(false);

  const name = $derived(providerName(provider));
  const host = $derived(provider === 'custom' ? hostOf(aiStore.provider('custom')?.endpoint ?? '') : '');

  onMount(() => cancelButton?.focus());

  async function allow() {
    if (granting) return;
    granting = true;
    try {
      await aiStore.grantConsent(provider, sends);
    } catch (e) {
      granting = false;
      ui.report(e);
      return;
    }
    onallow();
  }
</script>

<div class="layer" {@attach portal}>
  <div class="scrim" role="presentation" onclick={oncancel}></div>
  <div
    class="sheet"
    role="dialog"
    data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    aria-describedby="{uid}-stays"
    tabindex="-1"
    data-testid="ai-consent"
    bind:this={sheet}
    {@attach viewModal}
    onkeydown={(e) => sheetKeys(e, sheet, oncancel)}
  >
    <h2 id="{uid}-title" data-testid="ai-consent-title">{ta('ai.consent.title', { project: project.info?.title ?? '', provider: name })}</h2>
    {#if host}<p class="host" data-testid="ai-consent-host"><bdi>{host}</bdi></p>{/if}
    <h3 class="label-caps" id="{uid}-sends">{ta('ai.consent.sends')}</h3>
    <ul class="sends" data-testid="ai-consent-sends" aria-labelledby="{uid}-sends">
      {#each sends as send (send)}
        <li data-testid="ai-consent-send" data-send={send}>{sendText(send)}</li>
      {/each}
    </ul>
    <p class="stays" id="{uid}-stays">{host ? ta('ai.consent.staysCustom', { host }) : ta('ai.consent.stays', { provider: name })}</p>
    <p class="hint">{ta('ai.consent.revokeHint')}</p>
    <div class="sheet-actions">
      <button type="button" class="btn-cancel" data-testid="ai-consent-cancel" bind:this={cancelButton} onclick={oncancel}>{ta('ai.consent.cancel')}</button>
      <button type="button" class="btn-action" data-testid="ai-consent-allow" disabled={granting} onclick={() => void allow()}>{ta('ai.consent.allow')}</button>
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 44;
    animation: fade 0.2s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(380px, 100vw);
    overflow-y: auto;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    padding: 16px 22px 32px;
    z-index: 45;
    color: var(--ink);
    animation: slide 0.18s var(--ease);
    scrollbar-width: thin;
  }
  .host {
    margin: -12px 0 18px;
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 12px;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  h2 {
    margin: 0 0 18px;
    padding: 4px 0 14px;
    border-bottom: 1px solid var(--line-soft);
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    line-height: 1.3;
    letter-spacing: -0.005em;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  h3 {
    margin: 0 0 8px;
    font-weight: 400;
  }
  .sends {
    margin: 0;
    padding: 0 0 0 18px;
    color: var(--ink-2);
    font-size: 14px;
    line-height: 1.6;
  }
  .sends li::marker {
    color: var(--ink-3);
  }
  .stays {
    margin: 18px 0 6px;
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  .hint {
    margin: 0 0 20px;
    font-size: 12px;
    color: var(--ink-3);
  }
  @keyframes slide {
    from {
      transform: translateX(16px);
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
  }
</style>
