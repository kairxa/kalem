<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import { clip, retryable, runnable } from '../../stores/research.svelte';
  import Icon from '../ui/Icon.svelte';
  import { sheetTabbables, trapSheetTab } from '../ui/sheet';

  let { opener: given = null }: { opener?: HTMLElement | null } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let bodyEl = $state<HTMLElement | null>(null);
  let hasMoreBelow = $state(false);
  let urlInput = $state<HTMLInputElement | null>(null);
  let textArea = $state<HTMLTextAreaElement | null>(null);
  const why = $derived(clip.error ? t(`clip.why.${clip.error.reason}` as MessageKey) : '');
  const detail = $derived(clip.error && (clip.error.reason === 'http' || clip.error.reason === 'unsupported') ? clip.error.detail : null);

  function syncScroll() {
    if (!bodyEl) {
      hasMoreBelow = false;
      return;
    }
    hasMoreBelow = bodyEl.scrollHeight - bodyEl.scrollTop - bodyEl.clientHeight > 4;
  }

  $effect(() => {
    if (!clip.open || !bodyEl) {
      hasMoreBelow = false;
      return;
    }
    void clip.fallback;
    void clip.error;
    void clip.running;
    const el = bodyEl;
    const frame = requestAnimationFrame(syncScroll);
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(syncScroll) : null;
    ro?.observe(el);
    if (el.firstElementChild) ro?.observe(el.firstElementChild);
    return () => {
      cancelAnimationFrame(frame);
      ro?.disconnect();
    };
  });

  $effect(() => {
    if (!clip.open || !sheet) return;
    const opener = untrack(() => given ?? (document.activeElement as HTMLElement | null));
    untrack(() => {
      if (!clip.running) urlInput?.focus();
      else sheet?.focus();
    });
    return () => {
      if (opener?.isConnected && opener !== document.body) opener.focus();
    };
  });

  $effect(() => {
    if (clip.fallback) void tick().then(() => textArea?.focus());
  });

  $effect(() => {
    if (clip.open && clip.running && !clip.fallback)
      void tick().then(() => {
        const active = document.activeElement;
        if (!sheet?.contains(active) || (active as HTMLButtonElement | null)?.disabled) sheet?.querySelector<HTMLElement>('[data-testid="clip-cancel"]')?.focus();
      });
  });

  $effect(() => {
    if (clip.open && !clip.running && !clip.fallback) void tick().then(() => {
      if (sheet?.contains(document.activeElement) && document.activeElement !== sheet) return;
      urlInput?.focus();
    });
  });

  function close() {
    if (clip.running) return;
    clip.close();
  }

  function onWindowKey(e: KeyboardEvent) {
    if (!clip.open || e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
    if (sheet?.contains(document.activeElement)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      if (clip.running) void clip.cancel();
      else close();
    } else if (e.key === 'Tab') {
      trapSheetTab(e, sheet, tabbables());
    }
  }

  function tabbables(): HTMLElement[] {
    return sheetTabbables(sheet);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (clip.running) void clip.cancel();
      else close();
      return;
    }
    if (e.key === 'Enter' && e.target === urlInput) {
      e.preventDefault();
      void clip.run();
      return;
    }
    if (e.key !== 'Tab') return;
    trapSheetTab(e, sheet, tabbables());
  }
</script>

<svelte:window onkeydown={onWindowKey} />

{#if clip.open}
  <div class="scrim" role="presentation" onclick={close}></div>
  <div
    class="sheet"
    role="dialog"
    data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    aria-busy={clip.running}
    tabindex="-1"
    data-testid="clip-sheet"
    bind:this={sheet}
    {onkeydown}
  >
    <header class="head">
      <h2 id="{uid}-title">{t('clip.title')}</h2>
      <button class="x" title={t('clip.close')} aria-label={t('clip.close')} data-testid="clip-close" disabled={clip.running} onclick={close}>
        <Icon name="close" size={14} />
      </button>
    </header>

    <div class="body-wrap">
      <div class="body" bind:this={bodyEl} onscroll={syncScroll}>
        <div class="body-inner">
          <p class="lede">{t('clip.lede')}</p>

          <div class="field">
            <label for="{uid}-url">{t(clip.fallback ? 'clip.urlOptional' : 'clip.url')}</label>
            <input
              id="{uid}-url"
              bind:this={urlInput}
              type="url"
              class="text"
              data-testid="clip-url"
              autocomplete="off"
              spellcheck="false"
              readonly={clip.running}
              aria-invalid={(!!clip.error && !clip.fallback) || undefined}
              aria-describedby={clip.error ? `${uid}-error` : undefined}
              bind:value={clip.url}
            />
          </div>
          {#if !clip.fallback}
            <label class="check">
              <input type="checkbox" data-testid="clip-images" bind:checked={clip.images} disabled={clip.running} />
              <span>{t('clip.images')}</span>
            </label>
          {/if}

          {#if clip.error}
            <div class="error" id="{uid}-error">
              <p role="alert" data-testid="clip-error" data-reason={clip.error.reason}>{why}</p>
              {#if detail}<p class="detail" data-testid="clip-error-detail">{detail}</p>{/if}
            </div>
          {/if}

          {#if clip.fallback}
            <div class="fallback" data-testid="clip-fallback" role="group" aria-labelledby="{uid}-fb">
              <p class="hint" id="{uid}-fb">{t('clip.fallbackHint')}</p>
              <div class="field">
                <label for="{uid}-title-in">{t('clip.titleLabel')}</label>
                <input id="{uid}-title-in" type="text" class="text" data-testid="clip-title" autocomplete="off" bind:value={clip.title} disabled={clip.running} />
              </div>
              <div class="field">
                <label for="{uid}-text">{t('clip.textLabel')}</label>
                <textarea id="{uid}-text" class="text area" rows="5" data-testid="clip-text" bind:this={textArea} bind:value={clip.text} disabled={clip.running}></textarea>
              </div>
            </div>
          {/if}
        </div>
      </div>
    </div>

    <footer class="foot" class:more-below={hasMoreBelow}>
      {#if clip.running && !clip.fallback}
        <p class="progress" role="status" data-testid="clip-progress"><span class="bar" aria-hidden="true"><i></i></span>{t('clip.progress')}</p>
      {/if}
      <div class="sheet-actions">
        {#if clip.fallback}
          {#if retryable(clip.error)}
            <button class="btn-cancel" data-testid="clip-run" disabled={clip.running || !runnable(clip.url)} onclick={() => void clip.run()}>{t('clip.retry')}</button>
          {:else if !clip.error}
            <button class="btn-cancel" data-testid="clip-back" disabled={clip.running} onclick={() => clip.backToUrl()}>{t('clip.backToUrl')}</button>
          {/if}
          <button class="btn-action" data-testid="clip-save-text" disabled={clip.running || !clip.text.trim()} onclick={() => void clip.saveText()}>{t('clip.saveText')}</button>
        {:else}
          {#if !clip.running}
            <button class="btn-cancel" data-testid="clip-offline" onclick={() => clip.offline()}>{t('clip.offline')}</button>
          {/if}
          {#if clip.running}
            <button class="btn-cancel" data-testid="clip-cancel" onclick={() => void clip.cancel()}>{t('clip.cancel')}</button>
          {/if}
          <button class="btn-action" data-testid="clip-run" disabled={clip.running || !runnable(clip.url)} onclick={() => void clip.run()}>{t('clip.run')}</button>
        {/if}
      </div>
    </footer>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 40;
    animation: fade 0.18s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(400px, 100vw);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    z-index: 41;
    animation: slide 0.18s var(--ease);
    outline: none;
  }
  .head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 22px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    line-height: 1.3;
    letter-spacing: -0.005em;
    color: var(--ink);
    text-wrap: balance;
  }
  .body-wrap {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 22px 24px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .x {
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-btn);
    display: grid;
    place-items: center;
    color: var(--ink-3);
    transition:
      background-color 0.15s,
      color 0.15s;
  }
  .x:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink-2);
  }
  .x:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .x:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .lede {
    margin: 0 0 16px;
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.55;
    color: var(--ink-2);
    text-wrap: pretty;
  }
  .field {
    display: flex;
    flex-direction: column;
    margin: 0 0 12px;
  }
  .field label {
    margin-bottom: 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .text {
    width: 100%;
    padding: 6px 9px;
    background: var(--bg);
    border: 1px solid color-mix(in srgb, var(--ink-3) 72%, var(--bg-drawer));
    border-radius: 4px;
    color: var(--ink);
    font-size: 14px;
  }
  .text[readonly] {
    color: var(--ink-2);
  }
  .text[aria-invalid='true'] {
    border-color: var(--shu);
  }
  .text:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 0;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .text[aria-invalid='true']:focus-visible {
    border-color: var(--shu);
    outline-color: var(--shu);
  }
  .area {
    resize: vertical;
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.5;
  }
  @media (max-height: 760px) {
    .area {
      min-height: 112px;
      max-height: 140px;
    }
  }
  .check {
    display: flex;
    align-items: center;
    gap: 9px;
    margin: 0 0 14px;
    padding: 2px 0;
    font-size: 14px;
    color: var(--ink);
    cursor: pointer;
  }
  .check input {
    appearance: none;
    -webkit-appearance: none;
    position: relative;
    flex: none;
    width: 14px;
    height: 14px;
    margin: 0;
    border-radius: 3px;
    border: 1px solid var(--ink-3);
    background: var(--bg);
    cursor: pointer;
    transition:
      background-color 0.15s,
      border-color 0.15s;
  }
  .check:hover input:not(:checked):not(:disabled) {
    border-color: var(--ink-2);
  }
  .check input:checked {
    background: var(--akari);
    border-color: var(--akari);
  }
  .check input:checked::after {
    content: '';
    position: absolute;
    left: 3px;
    top: 2px;
    width: 6.5px;
    height: 3.5px;
    border-left: 1.7px solid var(--bg);
    border-bottom: 1.7px solid var(--bg);
    transform: rotate(-45deg);
  }
  .check input:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .check input:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .error {
    margin: 0 0 12px;
    font-size: 13px;
    line-height: 1.45;
    color: var(--shu);
    overflow-wrap: anywhere;
  }
  .error p {
    margin: 0;
  }
  .error .detail {
    margin-top: 2px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .fallback {
    border-top: 1px solid var(--line-soft);
    padding-top: 14px;
  }
  .hint {
    margin: 0 0 12px;
    font-size: 13px;
    line-height: 1.45;
    color: var(--ink-3);
  }
  .foot {
    position: relative;
    z-index: 1;
    flex: none;
    padding: 14px 22px 20px;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    gap: 10px;
    transition:
      border-color 0.15s,
      box-shadow 0.15s;
  }
  .foot.more-below {
    border-top-color: var(--line);
    box-shadow: 0 -8px 18px -8px color-mix(in oklch, var(--shadow) 65%, transparent);
  }
  .progress {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 12px;
    color: var(--ink-2);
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
    width: 100%;
    height: 100%;
    background: color-mix(in oklch, var(--akari) 70%, transparent);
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
