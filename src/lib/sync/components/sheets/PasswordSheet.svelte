<script lang="ts">
  import { tick, untrack, type Snippet } from 'svelte';
  import { t } from '../../../i18n';
  import { ui } from '../../../stores/ui.svelte';
  import { portal, sheetKeys, viewModal, viewModalLock } from '../../../components/ui/sheet';
  import { ts } from '../../i18n';
  import NewPassword from '../NewPassword.svelte';

  let {
    testid,
    title,
    lines,
    warnFirstLine = false,
    mode,
    fieldLabel,
    newLogin,
    action,
    tone,
    busy,
    busyText,
    line,
    opener = null,
    onsubmit,
    onclose,
    extra,
  }: {
    testid: string;
    title: string;
    lines: string[];
    warnFirstLine?: boolean;
    mode: 'single' | 'change';
    fieldLabel?: string;
    newLogin?: string;
    action: string;
    tone: 'plain' | 'danger';
    busy: boolean;
    busyText: string;
    line: string | null;
    opener?: HTMLElement | null;
    onsubmit: (
      passwords: { password: string } | { current: string; fresh: string; strong: boolean; scored: boolean },
    ) => void;
    onclose: () => void;
    extra?: Snippet;
  } = $props();

  const uid = $props.id();
  const bodyIds = $derived(lines.map((_, i) => `${uid}-line-${i}`).join(' '));
  let sheet = $state<HTMLElement | null>(null);
  let password = $state('');
  let current = $state('');
  let show = $state(false);
  let showCurrent = $state(false);
  let fresh = $state('');
  let freshStrong = $state(false);
  let freshScored = $state(false);
  let freshBox = $state<{ scoreNow: () => Promise<void> } | null>(null);

  $effect(() => {
    if (!sheet) return;
    const back = untrack(() => opener ?? (document.activeElement as HTMLElement | null));
    untrack(() => {
      sheet?.querySelector<HTMLElement>('input')?.focus();
    });
    return () => {
      void tick().then(() => {
        const lost = !document.activeElement || document.activeElement === document.body;
        if (lost && !ui.hasViewModal && back?.isConnected) back.focus();
      });
    };
  });

  const blank = $derived(
    mode === 'single' ? password.trim() === '' : current.trim() === '' || fresh.trim() === '',
  );

  async function submit(): Promise<void> {
    if (busy || blank) return;
    if (mode === 'change') {
      if (!freshScored) await freshBox?.scoreNow();
      onsubmit({ current, fresh, strong: freshStrong, scored: freshScored });
    } else {
      onsubmit({ password });
    }
  }

  function close(): void {
    if (busy) return;
    password = '';
    current = '';
    fresh = '';
    onclose();
  }
</script>

<div class="layer" {@attach portal}>
  <div class="scrim" role="presentation" onclick={close}></div>
  <div
    class="sheet"
    role="dialog"
    data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    aria-describedby={lines.length > 0 ? bodyIds : undefined}
    tabindex="-1"
    data-testid={testid}
    bind:this={sheet}
    {@attach viewModal}
    {@attach viewModalLock(busy)}
    onkeydown={(e) => sheetKeys(e, sheet, close)}
  >
    <h2 id="{uid}-title">{title}</h2>
    {#each lines as body, i (`line-${i}`)}
      <p class="body" class:warning={warnFirstLine && i === 0} id="{uid}-line-{i}">{body}</p>
    {/each}
    {#if mode === 'single'}
      <div class="field">
        <label for="{uid}-password" id="{uid}-password-label">{fieldLabel}</label>
        <div class="row">
          <input
            id="{uid}-password"
            class="text"
            type={show ? 'text' : 'password'}
            autocomplete="current-password"
            spellcheck="false"
            data-testid="sync-password-field"
            aria-invalid={line !== null}
            readonly={busy}
            bind:value={password}
            onkeydown={(e) => {
              if (e.key === 'Enter') void submit();
            }}
          />
          <button
            type="button"
            class="link"
            data-testid="sync-password-show"
            aria-controls="{uid}-password"
            aria-describedby="{uid}-password-label"
            onclick={() => (show = !show)}
          >
            {show ? ts('sync.signup.hide') : ts('sync.signup.show')}
          </button>
        </div>
      </div>
    {:else}
      <div class="field">
        <label for="{uid}-current" id="{uid}-current-label">{ts('sync.field.currentPassword')}</label>
        <div class="row">
          <input
            id="{uid}-current"
            class="text"
            type={showCurrent ? 'text' : 'password'}
            autocomplete="current-password"
            spellcheck="false"
            data-testid="sync-password-current"
            aria-invalid={line !== null}
            readonly={busy}
            bind:value={current}
            onkeydown={(e) => {
              if (e.key === 'Enter') void submit();
            }}
          />
          <button
            type="button"
            class="link"
            data-testid="sync-password-show-current"
            aria-controls="{uid}-current"
            aria-describedby="{uid}-current-label"
            onclick={() => (showCurrent = !showCurrent)}
          >
            {showCurrent ? ts('sync.signup.hide') : ts('sync.signup.show')}
          </button>
        </div>
      </div>
      <NewPassword
        bind:this={freshBox}
        login={newLogin ?? ''}
        testidPrefix="sync-password-new"
        fieldLabel="sync.field.newPassword"
        bind:value={fresh}
        bind:strong={freshStrong}
        bind:scored={freshScored}
      />
    {/if}
    {@render extra?.()}
    {#if busy}
      <p class="note">{busyText}</p>
    {/if}
    {#if line}
      <p class="error" role="alert" data-testid="sync-password-line">{line}</p>
    {/if}
    <p class="visually-hidden" role="status" data-testid="sync-password-announce">{busy ? busyText : (line ?? '')}</p>
    <div class="sheet-actions">
      <button type="button" class="btn-cancel" data-testid="sync-password-cancel" aria-disabled={busy} onclick={close}>
        {t('confirm.cancel')}
      </button>
      <button
        type="button"
        class="btn-action"
        class:danger={tone === 'danger'}
        data-testid="sync-password-action"
        aria-disabled={busy || blank}
        aria-busy={busy}
        onclick={() => void submit()}
      >
        {action}
      </button>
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
  .body {
    margin: 0 0 8px;
    font-size: 13px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  .warning {
    color: var(--shu);
  }
  .field {
    display: flex;
    flex-direction: column;
    margin: 14px 0 0;
  }
  .field label {
    padding: 0;
    margin-bottom: 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .text {
    flex: 1;
    min-width: 0;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font: inherit;
    font-size: 13px;
  }
  .text:focus-visible {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .text[aria-invalid='true'] {
    border-color: var(--shu);
  }
  .link {
    flex: none;
    padding: 3px 0;
    font-size: 13px;
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
  .link:hover {
    color: var(--ink);
    text-decoration-color: var(--ink-3);
  }
  .note {
    margin: 10px 0 0;
    font-size: 12px;
    color: var(--ink-2);
  }
  .error {
    margin: 10px 0 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--shu);
    overflow-wrap: anywhere;
  }
  .sheet-actions {
    margin-block-start: var(--sheet-action-gap);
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
