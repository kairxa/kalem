<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { removeLink, setLink } from '../../editor/format';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import { ui } from '../../stores/ui.svelte';

  const uid = $props.id();
  const W = 320;
  const req = $derived(ui.linkPopover);
  let box = $state<HTMLElement | null>(null);
  let url = $state('');

  const pos = $derived.by(() => {
    if (!req) return { left: 0, top: 0 };
    const left = Math.max(8, Math.min(req.left - 12, window.innerWidth - W - 8));
    const below = req.bottom + 8;
    return { left, top: below + 96 > window.innerHeight ? Math.max(8, req.top - 96) : below };
  });

  $effect(() => {
    const r = req;
    if (!r) return;
    untrack(() => {
      url = r.url;
      void tick().then(() => {
        const input = box?.querySelector<HTMLInputElement>('[data-testid="link-url"]');
        input?.focus();
        input?.select();
      });
    });
  });

  function close() {
    ui.linkPopover = null;
    editorView()?.focus();
  }

  function apply() {
    const view = editorView();
    if (view && url.trim()) setLink(url)(view);
    else if (view && req?.existing) removeLink(view);
    close();
  }

  function unlink() {
    const view = editorView();
    if (view) removeLink(view);
    close();
  }

  function onkeydown(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Tab' && box) {
      const list = [...box.querySelectorAll<HTMLElement>('input, button')];
      const i = list.indexOf(document.activeElement as HTMLElement);
      const next = list[(i + (e.shiftKey ? -1 : 1) + list.length) % list.length];
      e.preventDefault();
      next?.focus();
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'Enter' && e.target instanceof HTMLInputElement) {
      e.preventDefault();
      apply();
    }
  }

  function onfocusout(e: FocusEvent) {
    const to = e.relatedTarget as Node | null;
    if (to && box && !box.contains(to)) ui.linkPopover = null;
  }

  function onpointerdown(e: PointerEvent) {
    if (box && !box.contains(e.target as Node)) ui.linkPopover = null;
  }
</script>

<svelte:window onpointerdown={req ? onpointerdown : undefined} />

{#if req}
  <div
    class="pop"
    role="dialog" data-chrome="popover"
    aria-modal="false"
    aria-labelledby="{uid}-l"
    tabindex="-1"
    data-testid="link-popover"
    style:left="{pos.left}px"
    style:top="{pos.top}px"
    style:width="{W}px"
    bind:this={box}
    {onkeydown}
    {onfocusout}
  >
    <label class="lbl" id="{uid}-l" for="{uid}-url">{t('link.url')}</label>
    <div class="row">
      <input
        id="{uid}-url"
        class="url"
        type="text"
        inputmode="url"
        spellcheck="false"
        autocomplete="off"
        data-testid="link-url"
        placeholder={t('link.placeholder')}
        bind:value={url}
      />
      <button class="btn primary" data-testid="link-apply" onclick={apply}>{t('link.apply')}</button>
    </div>
    {#if req.existing}
      <button class="unlink" data-testid="link-remove" onclick={unlink}>{t('link.remove')}</button>
    {/if}
  </div>
{/if}

<style>
  .pop {
    position: fixed;
    z-index: 45;
    padding: 10px 12px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 18px 36px -20px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
    color: var(--ink-2);
    animation: pop-in 0.14s var(--ease);
  }
  .lbl {
    font-size: 12px;
    color: var(--ink-3);
  }
  .row {
    display: flex;
    gap: 6px;
  }
  .url {
    flex: 1;
    min-width: 0;
    height: 28px;
    padding: 0 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 5px;
    font-size: 13px;
    color: var(--ink);
    outline: none;
  }
  .url:focus {
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
  }
  .url::placeholder {
    color: var(--ink-3);
  }
  .btn {
    height: 28px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .btn.primary {
    color: var(--akari);
    border-color: color-mix(in oklch, var(--akari) 45%, transparent);
  }
  .btn:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .btn.primary:hover {
    background: color-mix(in oklch, var(--akari) 14%, transparent);
    color: var(--ink);
  }
  .unlink {
    align-self: flex-start;
    padding: 2px 0;
    font-size: 12px;
    color: var(--ink-3);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 3px;
  }
  .unlink:hover {
    color: var(--shu);
  }
  @keyframes pop-in {
    from {
      opacity: 0;
      transform: translateY(3px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pop {
      animation: none;
    }
  }
</style>
